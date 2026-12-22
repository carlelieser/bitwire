//! The status and headers of a probe's response, as a job keeps and shows
//! them (ARCHITECTURE §5, Last response). Only the value of a header that
//! cannot carry a secret is kept, so the stored form is safe in a plain column.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most headers kept; the rest are counted in `omittedHeaders`.
pub const MAX_HEADERS: usize = 64;
/// Longest header name kept, in bytes; a header with a longer one is omitted.
pub const MAX_NAME_BYTES: usize = 128;
/// Longest header value kept, in bytes; a longer one is cut and flagged.
pub const MAX_VALUE_BYTES: usize = 256;

/// Headers whose values are kept: none of them names a person, a session, or
/// a link. Any other header, `Set-Cookie`, `WWW-Authenticate`, `Location`, and
/// an echoed `Authorization` among them, keeps its name alone.
const OPEN_HEADERS: &[&str] = &[
    "accept-ranges",
    "age",
    "cache-control",
    "content-disposition",
    "content-encoding",
    "content-language",
    "content-length",
    "content-range",
    "content-type",
    "date",
    "etag",
    "expires",
    "last-modified",
    "retry-after",
    "server",
    "vary",
];

/// What a probe's response said: its status and the headers it sent, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResponse {
    pub status: u16,
    pub headers: Vec<ResponseHeader>,
    /// How many headers past the cap, or with a name too long, are not listed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub omitted_headers: u32,
}

/// One response header: its name, and its value unless it may be secret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResponseHeader {
    pub name: String,
    /// Absent when the header may hold a secret, or its value is not text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The value was longer than the cap and `value` is its start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_value_cut: bool,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl ProbeResponse {
    /// Keeps `status` and `headers`, withholding the values that may be
    /// secret and capping what is kept.
    pub fn capture<'a>(status: u16, headers: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Self {
        let mut kept = Vec::new();
        let mut omitted: usize = 0;
        for (name, value) in headers {
            if kept.len() == MAX_HEADERS || name.len() > MAX_NAME_BYTES {
                omitted += 1;
            } else {
                kept.push(header(name, value));
            }
        }
        Self {
            status,
            headers: kept,
            omitted_headers: u32::try_from(omitted).unwrap_or(u32::MAX),
        }
    }
}

fn header(name: &str, value: &[u8]) -> ResponseHeader {
    let is_open = OPEN_HEADERS.iter().any(|open| open.eq_ignore_ascii_case(name));
    let text = std::str::from_utf8(value).ok().filter(|_| is_open);
    let (value, is_value_cut) = match text {
        Some(text) => cut(text),
        None => (None, false),
    };
    ResponseHeader {
        name: name.to_owned(),
        value,
        is_value_cut,
    }
}

fn cut(text: &str) -> (Option<String>, bool) {
    let text = text.trim();
    if text.len() <= MAX_VALUE_BYTES {
        return (Some(text.to_owned()), false);
    }
    let end = (0..=MAX_VALUE_BYTES)
        .rev()
        .find(|at| text.is_char_boundary(*at))
        .unwrap_or(0);
    (Some(text[..end].to_owned()), true)
}
