use std::ops::Range;

use bytes::Bytes;
use http::header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, ETAG, IF_RANGE, RANGE};
use http::{HeaderName, HeaderValue, Method, Request, Response, StatusCode};
use hyper::body::Incoming;

use super::body::{Body, Sending, Source, empty, index, stream};
use super::digest::WRONG_CONTENT;
use super::{Fault, Generated, Resource};

/// The ETag of every generated body: its bytes never change.
const GENERATED_ETAG: &str = "\"generated\"";

enum Requested {
    Whole,
    Part(Range<u64>),
    Unsatisfiable,
}

pub(super) fn serve(resource: &Resource, request: &Request<Incoming>, sending: Sending) -> Response<Body> {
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
        Source::Stored(body),
        Sending {
            fault,
            rate: sending.rate,
            is_digest_wrong: false,
            wire: sending.wire,
        },
    ));
    response.headers_mut().extend(digests);
    *response.status_mut() = status(is_partial);
    let content_range =
        is_partial.then(|| format!("bytes {}-{}/{len}", sent.start, sent.end.saturating_sub(1)));
    set_headers(
        &mut response,
        resource.etag.as_deref(),
        sent.end - sent.start,
        content_range,
    );
    response
}

pub(super) fn serve_generated(
    content: &Generated,
    request: &Request<Incoming>,
    sending: Sending,
    is_corrupt: bool,
) -> Response<Body> {
    let len = content.len;
    let range = request.headers().get(RANGE).and_then(|value| value.to_str().ok());
    let (sent, is_partial) = match range.map(|range| parse_range(range, len)) {
        None => (0..len, false),
        Some(Some(range)) => (range, true),
        Some(None) => return unsatisfiable(len),
    };
    let body_len = if request.method() == Method::HEAD {
        0
    } else {
        index(sent.end - sent.start)
    };
    let source = Source::Generated {
        content: *content,
        start: sent.start,
        len: body_len,
        corrupt: is_corrupt,
    };
    let mut response = Response::new(stream(source, sending));
    *response.status_mut() = status(is_partial);
    let content_range = is_partial.then(|| format!("bytes {}-{}/{len}", sent.start, sent.end - 1));
    set_headers(
        &mut response,
        Some(GENERATED_ETAG),
        sent.end - sent.start,
        content_range,
    );
    response
}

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
    etag: Option<&str>,
    length: u64,
    content_range: Option<String>,
) {
    let headers = response.headers_mut();
    headers.insert(ACCEPT_RANGES, "bytes".parse().expect("header"));
    headers.insert(CONTENT_LENGTH, length.into());
    if let Some(etag) = etag {
        headers.insert(ETAG, etag.parse().expect("ETag header"));
    }
    if let Some(content_range) = content_range {
        headers.insert(CONTENT_RANGE, content_range.parse().expect("header"));
    }
}

fn status(is_partial: bool) -> StatusCode {
    if is_partial {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    }
}

fn unsatisfiable(len: u64) -> Response<Body> {
    let mut response = empty(StatusCode::RANGE_NOT_SATISFIABLE);
    response
        .headers_mut()
        .insert(CONTENT_RANGE, format!("bytes */{len}").parse().expect("header"));
    response
}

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
