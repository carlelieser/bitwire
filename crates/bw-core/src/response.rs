//! The status and headers of a probe's response, as a job keeps and shows
//! them (ARCHITECTURE §5, Last response). Only the value of a header that
//! is not known to carry a secret is kept, so the stored form is safe in a plain
//! table.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::bounded::OriginText;

/// Most distinct header names kept; the lines of the rest are counted in
/// `omittedHeaders`.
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
    /// The origin (`https://cdn.example.net`) of the site that answered, when
    /// redirects ended on another site than the link's. Never a path, a
    /// query, or a login, which can carry a secret. Within an origin's bound,
    /// so one stored before the bounds is cut as it is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_by: Option<OriginText>,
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
    /// How many lines carried this name, when more than one; `value` is the
    /// first line's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl ProbeResponse {
    /// Keeps `status` and `headers`, withholding the values that may be
    /// secret and capping what is kept. A name sent several times is one
    /// entry, with its first value and how many lines carried it, and the
    /// headers whose values are kept come before the others, so a flood of
    /// one cannot push the headers that matter past the cap.
    pub fn capture<'a>(status: u16, headers: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Self {
        let mut groups: Vec<Group<'a>> = Vec::new();
        let mut omitted: usize = 0;
        for (name, value) in headers {
            if name.len() > MAX_NAME_BYTES {
                omitted += 1;
            } else if let Some(group) = groups
                .iter_mut()
                .find(|group| group.name.eq_ignore_ascii_case(name))
            {
                group.lines += 1;
            } else {
                groups.push(Group {
                    name,
                    value,
                    lines: 1,
                });
            }
        }
        groups.sort_by_key(|group| !is_open(group.name));
        let dropped = groups.split_off(groups.len().min(MAX_HEADERS));
        omitted += dropped.iter().map(|group| group.lines).sum::<usize>();
        Self {
            status,
            headers: groups.iter().map(Group::header).collect(),
            omitted_headers: u32::try_from(omitted).unwrap_or(u32::MAX),
            answered_by: None,
        }
    }

    /// Names the site that answered after redirects: `answered`'s origin
    /// when it is not `link`'s, with nothing else of the URL.
    #[must_use]
    pub fn answered_from(self, link: &Url, answered: &Url) -> Self {
        let is_other = answered.origin() != link.origin();
        Self {
            answered_by: is_other.then(|| OriginText::cut(answered.origin().ascii_serialization())),
            ..self
        }
    }
}

/// The lines of one header name.
struct Group<'a> {
    name: &'a str,
    value: &'a [u8],
    lines: usize,
}

impl Group<'_> {
    fn header(&self) -> ResponseHeader {
        let text = std::str::from_utf8(self.value)
            .ok()
            .filter(|_| is_open(self.name));
        let (value, is_value_cut) = match text {
            Some(text) => cut(text),
            None => (None, false),
        };
        ResponseHeader {
            name: self.name.to_owned(),
            value,
            is_value_cut,
            count: (self.lines > 1).then(|| u32::try_from(self.lines).unwrap_or(u32::MAX)),
        }
    }
}

fn is_open(name: &str) -> bool {
    OPEN_HEADERS.iter().any(|open| open.eq_ignore_ascii_case(name))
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
