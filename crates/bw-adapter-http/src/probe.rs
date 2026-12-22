//! Reading what a probe learned from the response to `Range: bytes=0-0`.

use http::{HeaderMap, StatusCode, header};
use url::Url;

use bw_core::ports::Probe;
use bw_core::response::ProbeResponse;
use bw_core::validator::Validator;

use crate::digest_headers;
use crate::headers::{content_range, disposition_name, http_date, text};

/// The probe for a response from `url`. A `206` proves range support and
/// carries the total size; a `200` means the server ignores ranges.
pub(crate) fn read(url: &Url, status: StatusCode, headers: &HeaderMap) -> Probe {
    let is_encoded = text(headers, header::CONTENT_ENCODING)
        .is_some_and(|coding| !coding.eq_ignore_ascii_case("identity"));
    let range = text(headers, header::CONTENT_RANGE).and_then(content_range);
    let is_partial = status == StatusCode::PARTIAL_CONTENT && range.is_some();
    let size = match (is_encoded, is_partial) {
        (true, _) => None,
        (false, true) => range.and_then(|range| range.total),
        (false, false) => text(headers, header::CONTENT_LENGTH).and_then(|length| length.parse().ok()),
    };
    let modified = text(headers, header::LAST_MODIFIED).and_then(http_date);
    Probe {
        size,
        has_ranges: is_partial && !is_encoded,
        validator: Validator::for_resume(text(headers, header::ETAG), modified),
        suggested_name: suggested_name(url, headers),
        mime: text(headers, header::CONTENT_TYPE).and_then(|value| value.parse().ok()),
        digests: digest_headers::whole_file(headers),
        modified,
        ..Probe::default()
    }
}

/// The response's status and headers as a job keeps them.
pub(crate) fn response(status: StatusCode, headers: &HeaderMap) -> ProbeResponse {
    let pairs = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_bytes()));
    ProbeResponse::capture(status.as_u16(), pairs)
}

/// The probe of an empty resource: `416` with `Content-Range: bytes */0`.
pub(crate) fn read_empty(status: StatusCode, headers: &HeaderMap) -> Option<Probe> {
    let is_empty = status == StatusCode::RANGE_NOT_SATISFIABLE
        && text(headers, header::CONTENT_RANGE) == Some("bytes */0");
    is_empty.then(|| Probe {
        size: Some(0),
        has_ranges: true,
        ..Probe::default()
    })
}

/// `Content-Disposition`'s file name, else the last segment of the URL path.
fn suggested_name(url: &Url, headers: &HeaderMap) -> Option<String> {
    let from_header = text(headers, header::CONTENT_DISPOSITION).and_then(disposition_name);
    from_header.or_else(|| {
        let segment = url.path_segments()?.next_back()?;
        let decoded = percent_encoding::percent_decode_str(segment).decode_utf8().ok()?;
        Some(decoded.into_owned()).filter(|name| !name.is_empty())
    })
}
