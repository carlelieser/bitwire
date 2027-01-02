use std::time::{Duration, SystemTime, UNIX_EPOCH};

use http::HeaderMap;

use bw_core::time::Timestamp;

pub(crate) fn text(headers: &HeaderMap, name: impl http::header::AsHeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok().map(str::trim)
}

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

pub(crate) fn content_length(value: &str) -> Option<u64> {
    value.trim().parse().ok()
}

/// A `Retry-After` delay in seconds or as an HTTP date, measured from `now`;
/// a date in the past counts as no delay.
pub(crate) fn retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    value.parse::<u64>().map(Duration::from_secs).ok().or_else(|| {
        httpdate::parse_http_date(value)
            .ok()
            .map(|at| at.duration_since(now).unwrap_or_default())
    })
}

/// The targets of a `Link` header (RFC 8288): the text inside each `<...>`.
/// Kept for mirror handling; nothing reads it yet.
pub(crate) fn link_targets(value: &str) -> Vec<&str> {
    value
        .split(',')
        .filter_map(|part| {
            let target = part.trim().strip_prefix('<')?.split_once('>')?.0;
            (!target.is_empty() && !target.contains(['<', ' ', '\t'])).then_some(target)
        })
        .collect()
}

pub(crate) fn http_date(value: &str) -> Option<Timestamp> {
    let at = httpdate::parse_http_date(value).ok()?;
    let seconds = at.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(Timestamp(i64::try_from(seconds).ok()?))
}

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
    fn link_targets_skip_parameters_and_malformed_parts() {
        let value = "</mirror/file.iso>; rel=\"alternate\", <https://example.com/x>, garbage";
        assert_eq!(link_targets(value), ["/mirror/file.iso", "https://example.com/x"]);
        assert_eq!(link_targets("<>"), Vec::<&str>::new());
    }

    #[test]
    fn retry_after_reads_seconds_and_dates() {
        assert_eq!(retry_after("30", UNIX_EPOCH), Some(Duration::from_secs(30)));
        assert_eq!(retry_after("soon", UNIX_EPOCH), None);
        assert!(
            retry_after("Fri, 01 Jan 2027 00:00:00 GMT", UNIX_EPOCH).is_some_and(|delay| !delay.is_zero())
        );
        assert_eq!(
            retry_after("Fri, 01 Jan 2027 00:00:00 GMT", SystemTime::now()),
            Some(Duration::from_secs(0))
        );
    }

    #[test]
    fn content_length_rejects_non_numbers() {
        assert_eq!(content_length("42"), Some(42));
        assert_eq!(content_length("4x"), None);
        assert_eq!(content_length("-1"), None);
    }
}
