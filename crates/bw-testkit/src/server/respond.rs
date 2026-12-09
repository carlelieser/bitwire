use std::convert::Infallible;
use std::io;
use std::ops::Range;
use std::time::Duration;

use bytes::Bytes;
use http::header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, ETAG, IF_RANGE, RANGE, RETRY_AFTER};
use http::{Method, Request, Response, StatusCode};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, StreamBody};
use hyper::body::{Frame, Incoming};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use super::{Fault, Recorded, Resource, State};

type Body = BoxBody<Bytes, io::Error>;

/// Bytes per body frame, so drops and stalls land mid-body.
const FRAME_LEN: usize = 1024;

pub(super) async fn respond(state: State, request: Request<Incoming>) -> Result<Response<Body>, Infallible> {
    let (fault, resource) = take(&state, &request);
    let Some(resource) = resource else {
        return Ok(empty(StatusCode::NOT_FOUND));
    };
    let response = match fault {
        Some(Fault::Status(code)) => empty(StatusCode::from_u16(code).expect("valid injected status")),
        Some(Fault::TooManyRequests { retry_after }) => too_many(retry_after.as_secs()),
        fault => serve(&resource, &request, fault),
    };
    Ok(response)
}

/// Records the request, pops its fault, and applies a pending ETag change.
fn take(state: &State, request: &Request<Incoming>) -> (Option<Fault>, Option<Resource>) {
    let header = |name| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let path = request.uri().path().to_owned();
    let mut shared = state.lock().expect("fault server lock");
    shared.requests.push(Recorded {
        method: request.method().to_string(),
        path: path.clone(),
        range: header(RANGE),
        if_range: header(IF_RANGE),
    });
    let fault = shared
        .faults
        .get_mut(&path)
        .and_then(std::collections::VecDeque::pop_front);
    let resource = shared.resources.get_mut(&path);
    if let (Some(Fault::ChangeEtag(etag)), Some(resource)) = (&fault, resource) {
        resource.etag = Some(etag.clone());
    }
    (fault, shared.resources.get(&path).cloned())
}

enum Requested {
    Whole,
    Part(Range<u64>),
    Unsatisfiable,
}

fn serve(resource: &Resource, request: &Request<Incoming>, fault: Option<Fault>) -> Response<Body> {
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
    let mut data = resource.body.slice(index(sent.start)..index(sent.end)).to_vec();
    if let Some(Fault::CorruptByte { offset }) = fault
        && sent.contains(&offset)
    {
        data[index(offset - sent.start)] ^= 0xff;
    }
    let body = if request.method() == Method::HEAD {
        Bytes::new()
    } else {
        Bytes::from(data)
    };
    let mut response = Response::new(stream(body, &fault));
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

type Sender = mpsc::Sender<Result<Frame<Bytes>, io::Error>>;

fn stream(body: Bytes, fault: &Option<Fault>) -> Body {
    let (sender, receiver) = mpsc::channel(4);
    let cut = match fault {
        Some(Fault::DropAfter(bytes) | Fault::StallAfter { bytes, .. }) => {
            Some(index(*bytes).min(body.len()))
        }
        _ => None,
    };
    let fault = fault.clone();
    tokio::spawn(async move {
        let Some(cut) = cut else {
            send(&sender, body).await;
            return;
        };
        if send(&sender, body.slice(..cut)).await && misbehave(fault.as_ref(), &sender).await {
            send(&sender, body.slice(cut..)).await;
        }
    });
    StreamBody::new(ReceiverStream::new(receiver)).boxed()
}

/// Sends `body` in frames; returns whether the client is still reading.
async fn send(sender: &Sender, body: Bytes) -> bool {
    for frame in body.chunks(FRAME_LEN) {
        if sender
            .send(Ok(Frame::data(Bytes::copy_from_slice(frame))))
            .await
            .is_err()
        {
            return false;
        }
    }
    true
}

/// How long a drop waits so bytes already sent reach the socket first.
const FLUSH_GRACE: Duration = Duration::from_millis(50);

/// Drops or stalls; returns whether to keep sending.
async fn misbehave(fault: Option<&Fault>, sender: &Sender) -> bool {
    if let Some(Fault::StallAfter { pause, .. }) = fault {
        tokio::time::sleep(*pause).await;
        return true;
    }
    tokio::time::sleep(FLUSH_GRACE).await;
    let dropped = io::Error::new(io::ErrorKind::ConnectionReset, "injected drop");
    let _ = sender.send(Err(dropped)).await;
    false
}

fn empty(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(stream(Bytes::new(), &None));
    *response.status_mut() = status;
    response
}

fn too_many(retry_after: u64) -> Response<Body> {
    let mut response = empty(StatusCode::TOO_MANY_REQUESTS);
    response.headers_mut().insert(RETRY_AFTER, retry_after.into());
    response
}

fn index(offset: u64) -> usize {
    usize::try_from(offset).expect("test bodies fit in memory")
}
