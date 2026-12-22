//! An opened range: checking the response matches the request, then
//! yielding its body chunk by chunk.

use async_trait::async_trait;
use bytes::Bytes;
use http::response::Parts;
use http::{StatusCode, header};
use http_body_util::BodyExt;
use hyper::body::Incoming;
use url::Url;

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, ProtocolError, Retry};
use bw_core::request::RangeRequest;

use crate::client::Fetched;
use crate::digest_headers;
use crate::failure::{from_status, from_transport, wrong_response};
use crate::headers::{content_range, text};
use crate::patience::Patience;

pub(crate) struct HttpStream {
    body: Incoming,
    url: Url,
    /// Bytes still owed for a closed range; `None` for an open-ended one.
    remaining: Option<u64>,
    /// How long each wait for the next frame may last.
    patience: Patience,
    digests: Option<ContentDigests>,
}

/// The stream for `fetched`, or why the response is not the requested range.
pub(crate) fn accept(
    request: &RangeRequest,
    fetched: Fetched,
    patience: Patience,
) -> Result<HttpStream, AdapterFailure> {
    let Fetched { response, url } = fetched;
    let (parts, body) = response.into_parts();
    check(request, &parts, &url)?;
    let remaining = (!request.is_open_ended()).then(|| request.range.end - request.range.start);
    Ok(HttpStream {
        body,
        url,
        remaining,
        patience,
        digests: content_digests(&parts),
    })
}

/// The response's content digests and the bytes they cover: the range of
/// a `206`, or the whole body of a `200`, to its end when it gives no
/// length. They are of the content as sent, any content coding included,
/// which is what is written, since nothing here decodes it.
fn content_digests(parts: &Parts) -> Option<ContentDigests> {
    let headers = &parts.headers;
    let covers = match parts.status {
        StatusCode::PARTIAL_CONTENT => {
            let range = text(headers, header::CONTENT_RANGE).and_then(content_range)?;
            range.first..range.last.checked_add(1)?
        }
        _ => match text(headers, header::CONTENT_LENGTH) {
            Some(length) => 0..length.parse().ok()?,
            None => 0..RangeRequest::OPEN_END,
        },
    };
    let digests = digest_headers::of_content(headers);
    (!digests.is_empty()).then_some(ContentDigests { covers, digests })
}

/// Why the response in `parts` is not the requested range, if it is not.
/// `200` to a request that carried `If-Range` means the remote changed.
fn check(request: &RangeRequest, parts: &Parts, url: &Url) -> Result<(), AdapterFailure> {
    let start = request.range.start;
    match parts.status {
        StatusCode::PARTIAL_CONTENT => {
            let range = text(&parts.headers, header::CONTENT_RANGE).and_then(content_range);
            match range {
                Some(range) if range.first == start => Ok(()),
                Some(_) => Err(wrong_response(
                    url,
                    JobErrorKind::Network,
                    "answered another range",
                )),
                None => Err(wrong_response(
                    url,
                    JobErrorKind::Network,
                    "sent a partial reply without Content-Range",
                )),
            }
        }
        StatusCode::OK if request.validator.is_some() => Err(wrong_response(
            url,
            JobErrorKind::RemoteChanged,
            "changed since the download began",
        )),
        StatusCode::OK if start != 0 => Err(wrong_response(
            url,
            JobErrorKind::HttpStatus,
            "ignored the range request",
        )),
        StatusCode::OK => Ok(()),
        status => Err(from_status(url, status, &parts.headers)),
    }
}

impl HttpStream {
    fn finish(&self) -> Result<Option<Bytes>, ProtocolError> {
        match self.remaining {
            Some(missing) if missing > 0 => Err(AdapterFailure::new(
                JobErrorKind::Network,
                Retry::Transient,
                format!(
                    "{} ended the range {missing} bytes early",
                    self.url.host_str().unwrap_or("the server")
                ),
            )
            .into()),
            _ => Ok(None),
        }
    }
}

#[async_trait]
impl ByteStream for HttpStream {
    fn answered_by(&self) -> Option<&Url> {
        Some(&self.url)
    }

    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        loop {
            if self.remaining == Some(0) {
                return Ok(None);
            }
            let next = self.patience.wait(&self.url, self.body.frame()).await?;
            let Some(frame) = next else {
                return self.finish();
            };
            let frame = frame.map_err(|error| from_transport(&self.url, &error))?;
            let Ok(mut data) = frame.into_data() else {
                continue;
            };
            if let Some(remaining) = self.remaining {
                let kept = usize::try_from(remaining).unwrap_or(usize::MAX).min(data.len());
                data.truncate(kept);
                self.remaining = Some(remaining - kept as u64);
            }
            if !data.is_empty() {
                return Ok(Some(data));
            }
        }
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        self.digests.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST: &str = "sha-256=:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=:";

    fn parts(status: u16, headers: &[(&str, &str)]) -> Parts {
        let mut response = http::Response::builder().status(status);
        for (name, value) in headers {
            response = response.header(*name, *value);
        }
        response.body(()).expect("response").into_parts().0
    }

    #[test]
    fn an_encoded_response_is_checked_as_sent() {
        let headers = [
            ("content-encoding", "gzip"),
            ("content-range", "bytes 10-19/40"),
            ("content-digest", DIGEST),
        ];

        let digests = content_digests(&parts(206, &headers)).expect("digests");

        assert_eq!(digests.covers, 10..20);
    }

    #[test]
    fn a_whole_body_without_a_length_is_covered_to_its_end() {
        let digests = content_digests(&parts(200, &[("content-digest", DIGEST)])).expect("digests");

        assert_eq!(digests.covers, 0..RangeRequest::OPEN_END);
    }
}
