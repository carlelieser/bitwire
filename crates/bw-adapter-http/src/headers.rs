//! Parsing the response headers a probe reads: `Content-Range`,
//! `Content-Disposition`, `Repr-Digest`, and dates.

use std::time::UNIX_EPOCH;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use http::HeaderMap;

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::time::Timestamp;

pub(crate) fn text(headers: &HeaderMap, name: impl http::header::AsHeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok().map(str::trim)
}

/// A `Content-Range` of `bytes first-last/total`; `total` is `None` for `*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContentRange {
    pub first: u64,
    pub last: u64,
    pub total: Option<u64>,
}

pub(crate) fn content_range(value: &str) -> Option<ContentRange> {
    let (span, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (first, last) = span.split_once('-')?;
    let total = match total.trim() {
        "*" => None,
        number => Some(number.parse().ok()?),
    };
    Some(ContentRange {
        first: first.trim().parse().ok()?,
        last: last.trim().parse().ok()?,
        total,
    })
}

pub(crate) fn http_date(value: &str) -> Option<Timestamp> {
    let at = httpdate::parse_http_date(value).ok()?;
    let seconds = at.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(Timestamp(i64::try_from(seconds).ok()?))
}

/// The file name from `Content-Disposition`, preferring `filename*`.
pub(crate) fn disposition_name(value: &str) -> Option<String> {
    let parameters: Vec<(String, String)> = parameters(value).collect();
    let extended = parameters
        .iter()
        .find(|(name, _)| name == "filename*")
        .and_then(|(_, value)| extended_value(value));
    let plain = || {
        parameters
            .iter()
            .find(|(name, _)| name == "filename")
            .map(|(_, value)| value.clone())
    };
    extended.or_else(plain).filter(|name| !name.is_empty())
}

/// `charset'language'percent-encoded` (RFC 8187); UTF-8 only.
fn extended_value(value: &str) -> Option<String> {
    let (charset, rest) = value.split_once('\'')?;
    let (_, encoded) = rest.split_once('\'')?;
    if !charset.eq_ignore_ascii_case("utf-8") {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(encoded).decode_utf8().ok()?;
    Some(decoded.into_owned())
}

/// `name=value` pairs after the first `;`, names lowercased, quotes removed.
fn parameters(value: &str) -> impl Iterator<Item = (String, String)> + '_ {
    split_unquoted(value, ';').skip(1).filter_map(|parameter| {
        let (name, value) = parameter.split_once('=')?;
        Some((name.trim().to_ascii_lowercase(), unquote(value.trim())))
    })
}

fn split_unquoted(value: &str, separator: char) -> impl Iterator<Item = &str> {
    let mut is_quoted = false;
    let mut is_escaped = false;
    value.split(move |character| {
        let is_split = character == separator && !is_quoted;
        if character == '"' && !is_escaped {
            is_quoted = !is_quoted;
        }
        is_escaped = character == '\\' && !is_escaped;
        is_split
    })
}

fn unquote(value: &str) -> String {
    let Some(inner) = value.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) else {
        return value.to_owned();
    };
    let mut unquoted = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        let is_escape = character == '\\';
        unquoted.extend(if is_escape {
            characters.next()
        } else {
            Some(character)
        });
    }
    unquoted
}

/// Whole-file digests from `Repr-Digest: sha-256=:<base64>:, ...` (RFC 9530).
pub(crate) fn repr_digests(value: &str) -> Vec<Checksum> {
    value.split(',').filter_map(repr_digest).collect()
}

fn repr_digest(member: &str) -> Option<Checksum> {
    let (name, value) = member.trim().split_once('=')?;
    let encoded = value.trim().strip_prefix(':')?.strip_suffix(':')?;
    let bytes = STANDARD.decode(encoded).ok()?;
    let algorithm = Algorithm::from_name(name.trim());
    let has_right_length = algorithm.digest_len().is_none_or(|length| length == bytes.len());
    has_right_length.then(|| Checksum {
        algorithm,
        expected: Digest::from_bytes(bytes),
        scope: ChecksumScope::WholeFile,
        resource: None,
        origin: ChecksumOrigin::Header,
        actual: None,
        verified_at: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disposition_prefers_the_extended_name() {
        let value = "attachment; filename=\"plain.iso\"; filename*=UTF-8''r%C3%A9sum%C3%A9.pdf";
        assert_eq!(disposition_name(value).as_deref(), Some("résumé.pdf"));
    }

    #[test]
    fn disposition_keeps_separators_inside_quotes() {
        let value = "attachment; filename=\"a; b \\\"c\\\".zip\"";
        assert_eq!(disposition_name(value).as_deref(), Some("a; b \"c\".zip"));
    }

    #[test]
    fn content_range_reads_an_unknown_total() {
        let range = content_range("bytes 5-9/*").expect("valid");
        assert_eq!((range.first, range.last, range.total), (5, 9, None));
    }

    #[test]
    fn repr_digest_skips_a_digest_of_the_wrong_length() {
        let sha256 = STANDARD.encode([7u8; 32]);
        let value = format!("sha-256=:{sha256}:, sha-512=:AAAA:");
        let digests = repr_digests(&value);
        assert_eq!(digests.len(), 1);
        assert_eq!(digests[0].algorithm, Algorithm::Sha256);
    }
}
