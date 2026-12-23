use std::convert::Infallible;
use std::ops::Range;
use std::sync::Arc;

use bytes::Bytes;
use http::header::{
    ACCEPT_RANGES, AUTHORIZATION, CONTENT_LENGTH, CONTENT_RANGE, ETAG, IF_RANGE, LOCATION, RANGE,
    RETRY_AFTER, WWW_AUTHENTICATE,
};
use http::{HeaderName, HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::BodyExt;
use hyper::body::Incoming;

use super::body::{Body, Sending, empty, index, stream};
use super::digest::WRONG_CONTENT;
use super::wire::{Flushes, Wire};
use super::{ConnectionId, Fault, Open, Recorded, Redirect, Resource, State};

pub(super) async fn respond(state: State, request: Request<Incoming>) -> Result<Response<Body>, Infallible> {
    let open = Open::response(&state);
    let Taken {
        fault,
        resource,
        redirect,
        is_digest_wrong,
        challenge,
    } = take(&state, &request);
    if let Some(lines) = challenge {
        return Ok(challenged(&lines));
    }
    if let Some(redirect) = redirect {
        return Ok(redirected(&redirect));
    }
    let wire = wire_of(&state, &request);
    let rate = state.lock().expect("fault server lock").rate;
    if let Some(Fault::HeldHeaders(gate) | Fault::HeldTooManyRequests { gate, .. }) = &fault {
        gate.pass().await;
    }
    let response = match (fault, resource) {
        (_, None) => empty(StatusCode::NOT_FOUND),
        (Some(Fault::Status(code)), _) => empty(StatusCode::from_u16(code).expect("valid injected status")),
        (
            Some(Fault::TooManyRequests { retry_after } | Fault::HeldTooManyRequests { retry_after, .. }),
            _,
        ) => too_many(retry_after.as_secs()),
        (fault, Some(resource)) => {
            let sending = Sending {
                fault,
                rate,
                is_digest_wrong,
                wire,
            };
            serve(&resource, &request, sending)
        }
    };
    Ok(response.map(|body| hold_until_sent(body, open)))
}

/// Keeps the response counted as in flight until its body is gone.
fn hold_until_sent(body: Body, open: Open) -> Body {
    body.map_frame(move |frame| {
        let _open = &open;
        frame
    })
    .boxed_unsync()
}

/// The clock the server was given, and the flushes of the request's connection.
fn wire_of(state: &State, request: &Request<Incoming>) -> Wire {
    let clock = Arc::clone(&state.lock().expect("fault server lock").timing.0);
    let flushes = request
        .extensions()
        .get::<Flushes>()
        .expect("the connection tracks its flushes")
        .clone();
    Wire {
        clock,
        flushes,
        state: Arc::clone(state),
    }
}

/// What the server has for one request.
struct Taken {
    fault: Option<Fault>,
    resource: Option<Resource>,
    redirect: Option<Redirect>,
    is_digest_wrong: bool,
    /// The challenges to answer with when the path asks for a sign-in
    /// the request did not give.
    challenge: Option<Vec<String>>,
}

/// Records the request, pops its fault, and applies a pending ETag change.
/// A request a sign-in turns away takes no fault and nothing else.
fn take(state: &State, request: &Request<Incoming>) -> Taken {
    let path = request.uri().path().to_owned();
    let mut shared = state.lock().expect("fault server lock");
    shared.requests.push(recorded(request, &path));
    let target = request
        .uri()
        .path_and_query()
        .map_or("/", |target| target.as_str());
    let authorization = header_of(request, AUTHORIZATION);
    let guard = shared.sign_ins.get_mut(&path);
    if let Some(lines) = guard.and_then(|guard| guard.turns_away(authorization.as_deref(), target)) {
        return Taken {
            fault: None,
            resource: None,
            redirect: None,
            is_digest_wrong: false,
            challenge: Some(lines),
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
        redirect: shared.redirects.get(&path).cloned(),
        is_digest_wrong,
        challenge: None,
    }
}

fn header_of(request: &Request<Incoming>, name: HeaderName) -> Option<String> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn recorded(request: &Request<Incoming>, path: &str) -> Recorded {
    let header = |name| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    Recorded {
        method: request.method().to_string(),
        version: request.version(),
        path: path.to_owned(),
        range: header(RANGE),
        if_range: header(IF_RANGE),
        headers: received(request),
        connection: request.extensions().get::<ConnectionId>().map_or(0, |id| id.0),
    }
}

/// Whether `range` is among the `chosen` ones, which then forget it.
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

enum Requested {
    Whole,
    Part(Range<u64>),
    Unsatisfiable,
}

fn serve(resource: &Resource, request: &Request<Incoming>, sending: Sending) -> Response<Body> {
    let fault = sending.fault;
    let len = resource.body.len() as u64;
    let (requested, is_partial) = match requested_range(resource, request, fault.as_ref()) {
        Requested::Whole => (0..len, false),
        Requested::Part(range) => (range, true),
        Requested::Unsatisfiable => return unsatisfiable(len),
    };
    let shift = if let Some(Fault::WrongRange { shift }) = fault {
        shift
    } else {
        0
    };
    let sent = (requested.start + shift).min(len)..(requested.end + shift).min(len);
    let digests = digest_headers(resource, &sent, sending.is_digest_wrong);
    let body = if request.method() == Method::HEAD {
        Bytes::new()
    } else {
        Bytes::from(bytes_sent(resource, &sent, fault.as_ref()))
    };
    let mut response = Response::new(stream(
        body,
        Sending {
            fault,
            rate: sending.rate,
            is_digest_wrong: false,
            wire: sending.wire,
        },
    ));
    response.headers_mut().extend(digests);
    *response.status_mut() = if is_partial {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };
    let content_range =
        is_partial.then(|| format!("bytes {}-{}/{len}", sent.start, sent.end.saturating_sub(1)));
    set_headers(&mut response, resource, sent.end - sent.start, content_range);
    response
}

/// The bytes `sent` of `resource`, with any byte the fault corrupts.
fn bytes_sent(resource: &Resource, sent: &Range<u64>, fault: Option<&Fault>) -> Vec<u8> {
    let mut data = resource.body.slice(index(sent.start)..index(sent.end)).to_vec();
    if let Some(Fault::CorruptByte { offset }) = fault
        && sent.contains(offset)
    {
        data[index(offset - sent.start)] ^= 0xff;
    }
    data
}

/// The digest fields `resource` sends with the bytes `sent`, of the
/// intended bytes, whatever a fault does to them, unless chosen wrong.
fn digest_headers(resource: &Resource, sent: &Range<u64>, is_wrong: bool) -> Vec<(HeaderName, HeaderValue)> {
    let intended = &resource.body[index(sent.start)..index(sent.end)];
    let content = if is_wrong { WRONG_CONTENT } else { intended };
    let fields = resource.digests.iter();
    fields
        .map(|field| field.header(&resource.body, content))
        .collect()
}

fn set_headers(
    response: &mut Response<Body>,
    resource: &Resource,
    length: u64,
    content_range: Option<String>,
) {
    let headers = response.headers_mut();
    headers.insert(ACCEPT_RANGES, "bytes".parse().expect("header"));
    headers.insert(CONTENT_LENGTH, length.into());
    if let Some(etag) = &resource.etag {
        headers.insert(ETAG, etag.parse().expect("ETag header"));
    }
    if let Some(content_range) = content_range {
        headers.insert(CONTENT_RANGE, content_range.parse().expect("header"));
    }
}

fn unsatisfiable(len: u64) -> Response<Body> {
    let mut response = empty(StatusCode::RANGE_NOT_SATISFIABLE);
    response
        .headers_mut()
        .insert(CONTENT_RANGE, format!("bytes */{len}").parse().expect("header"));
    response
}

/// Honors `Range` unless `If-Range` is stale or the fault says to ignore it.
fn requested_range(resource: &Resource, request: &Request<Incoming>, fault: Option<&Fault>) -> Requested {
    let header = |name| request.headers().get(name).and_then(|value| value.to_str().ok());
    let if_range = header(IF_RANGE);
    let is_stale = if_range.is_some() && if_range != resource.etag.as_deref();
    match header(RANGE) {
        None => Requested::Whole,
        Some(_) if is_stale || matches!(fault, Some(Fault::IgnoreRange)) => Requested::Whole,
        Some(range) => {
            parse_range(range, resource.body.len() as u64).map_or(Requested::Unsatisfiable, Requested::Part)
        }
    }
}

/// Parses `bytes=a-b`, `bytes=a-`, and `bytes=-n` against a body of `len` bytes.
fn parse_range(header: &str, len: u64) -> Option<Range<u64>> {
    let (start, end) = header.strip_prefix("bytes=")?.split_once('-')?;
    let range = match (start.parse::<u64>().ok(), end.parse::<u64>().ok()) {
        (Some(start), Some(last)) => start..(last + 1).min(len),
        (Some(start), None) if end.is_empty() => start..len,
        (None, Some(suffix)) if start.is_empty() => len.saturating_sub(suffix)..len,
        _ => return None,
    };
    (range.start < range.end).then_some(range)
}

fn too_many(retry_after: u64) -> Response<Body> {
    let mut response = empty(StatusCode::TOO_MANY_REQUESTS);
    response.headers_mut().insert(RETRY_AFTER, retry_after.into());
    response
}
