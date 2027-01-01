use std::convert::Infallible;
use std::sync::Arc;

use http::header::{AUTHORIZATION, IF_RANGE, LOCATION, RANGE, RETRY_AFTER, WWW_AUTHENTICATE};
use http::{HeaderName, Request, Response, StatusCode};
use http_body_util::BodyExt;
use hyper::body::Incoming;

use super::body::{Body, Sending, empty};
use super::serve::{serve, serve_generated};
use super::wire::{Flushes, Wire};
use super::{ConnectionId, Fault, Generated, Open, Recorded, Redirect, Resource, State};

pub(super) async fn respond(state: State, request: Request<Incoming>) -> Result<Response<Body>, Infallible> {
    let open = Open::response(&state);
    let Taken {
        mut fault,
        resource,
        generated,
        redirect,
        is_digest_wrong,
        challenge,
        is_corrupt,
        drop_after,
        always_429,
    } = take(&state, &request);
    if always_429 {
        return Ok(too_many(0));
    }
    if let Some(drop_after) = drop_after {
        fault = Some(Fault::DropAfter(drop_after));
    }
    if let Some(lines) = challenge {
        return Ok(challenged(&lines));
    }
    if let Some(Fault::HeldHeaders(gate) | Fault::HeldTooManyRequests { gate, .. }) = &fault {
        gate.pass().await;
    }
    if let Some(redirect) = redirect {
        return Ok(redirected(&redirect));
    }
    let wire = wire_of(&state, &request);
    let rate = state.lock().expect("fault server lock").rate;
    let sending = Sending {
        fault,
        rate,
        is_digest_wrong,
        wire,
    };
    let response = match (resource, generated) {
        (None, None) => empty(StatusCode::NOT_FOUND),
        (Some(resource), _) => {
            refused(sending.fault.as_ref()).unwrap_or_else(|| serve(&resource, &request, sending))
        }
        (None, Some(content)) => refused(sending.fault.as_ref()).unwrap_or_else(|| {
            serve_generated(&content, &request, sending, is_corrupt)
        })
    };
    Ok(response.map(|body| hold_until_sent(body, open)))
}

fn refused(fault: Option<&Fault>) -> Option<Response<Body>> {
    match fault? {
        Fault::Status(code) => Some(empty(StatusCode::from_u16(*code).expect("valid injected status"))),
        Fault::TooManyRequests { retry_after } | Fault::HeldTooManyRequests { retry_after, .. } => {
            Some(too_many(retry_after.as_secs()))
        }
        _ => None,
    }
}

fn hold_until_sent(body: Body, open: Open) -> Body {
    body.map_frame(move |frame| {
        let _open = &open;
        frame
    })
    .boxed_unsync()
}

fn wire_of(state: &State, request: &Request<Incoming>) -> Wire {
    let clock = Arc::clone(&state.lock().expect("fault server lock").timing.clock);
    let flushes = request
        .extensions()
        .get::<Flushes>()
        .expect("the connection tracks its flushes")
        .clone();
    Wire {
        clock,
        flushes,
        state: Arc::clone(state),
        path: request.uri().path().to_owned(),
    }
}

struct Taken {
    fault: Option<Fault>,
    resource: Option<Resource>,
    generated: Option<Generated>,
    redirect: Option<Redirect>,
    is_digest_wrong: bool,
    challenge: Option<Vec<String>>,
    is_corrupt: bool,
    drop_after: Option<u64>,
    always_429: bool,
}

/// A request a sign-in turns away takes no fault.
fn take(state: &State, request: &Request<Incoming>) -> Taken {
    let path = request.uri().path().to_owned();
    let mut shared = state.lock().expect("fault server lock");
    shared.requests.push(recorded(request));
    let since_start = shared.timing.since_start();
    let source = shared.sources.entry(path.clone()).or_default();
    source.attempts.push(since_start);
    let target = request
        .uri()
        .path_and_query()
        .map_or("/", |target| target.as_str());
    let authorization = header_of(request, AUTHORIZATION);
    let is_corrupt = shared.corrupt_generated;
    let drop_after = shared.drop_after;
    let always_429 = shared.always_429;
    let guard = shared.sign_ins.get_mut(&path);
    if let Some(lines) = guard.and_then(|guard| guard.turns_away(authorization.as_deref(), target)) {
        return Taken {
            fault: None,
            resource: None,
            generated: None,
            redirect: None,
            is_digest_wrong: false,
            challenge: Some(lines),
            is_corrupt,
            drop_after,
            always_429,
        };
    }
    let fault = shared
        .faults
        .get_mut(&path)
        .and_then(std::collections::VecDeque::pop_front);
    let resource = shared.resources.get_mut(&path);
    if let (Some(Fault::ChangeEtag(etag)), Some(resource)) = (&fault, resource) {
        resource.etag = Some(etag.clone());
    }
    let chosen = shared.wrong_digests.get_mut(&path);
    let is_digest_wrong = chosen.zip(header_of(request, RANGE)).is_some_and(take_chosen);
    Taken {
        fault,
        resource: shared.resources.get(&path).cloned(),
        generated: shared.generated.get(&path).copied(),
        redirect: shared.redirects.get(&path).cloned(),
        is_digest_wrong,
        challenge: None,
        is_corrupt,
        drop_after,
        always_429,
    }
}

fn header_of(request: &Request<Incoming>, name: HeaderName) -> Option<String> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn recorded(request: &Request<Incoming>) -> Recorded {
    Recorded {
        method: request.method().to_string(),
        version: request.version(),
        path: request.uri().path().to_owned(),
        query: request.uri().query().map(str::to_owned),
        range: header_of(request, RANGE),
        if_range: header_of(request, IF_RANGE),
        headers: received(request),
        connection: request.extensions().get::<ConnectionId>().map_or(0, |id| id.0),
    }
}

fn take_chosen((chosen, range): (&mut Vec<String>, String)) -> bool {
    let Some(at) = chosen.iter().position(|wanted| *wanted == range) else {
        return false;
    };
    chosen.remove(at);
    true
}

fn received(request: &Request<Incoming>) -> Vec<(String, String)> {
    request
        .headers()
        .iter()
        .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_owned())))
        .collect()
}

fn challenged(lines: &[String]) -> Response<Body> {
    let mut response = empty(StatusCode::UNAUTHORIZED);
    for line in lines {
        let value = line.parse().expect("a valid WWW-Authenticate header");
        response.headers_mut().append(WWW_AUTHENTICATE, value);
    }
    response
}

fn redirected(redirect: &Redirect) -> Response<Body> {
    let mut response = empty(redirect.status);
    response.headers_mut().insert(
        LOCATION,
        redirect.location.parse().expect("a valid Location header"),
    );
    response
}

fn too_many(retry_after: u64) -> Response<Body> {
    let mut response = empty(StatusCode::TOO_MANY_REQUESTS);
    response.headers_mut().insert(RETRY_AFTER, retry_after.into());
    response
}
