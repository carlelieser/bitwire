//! What a job's request context may hold (F-2.6): header names are tokens,
//! values are printable ASCII, the headers Bitwire sets stay its own, and a
//! referrer is a plain `http` or `https` URL. A refusal names the option and
//! a valid header name, never a value.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::request::RequestContext;

/// The per-job option a refusal is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum RequestField {
    Headers,
    Cookies,
    UserAgent,
    Referrer,
    MaxConnections,
}

/// Why a request option was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestRefusal {
    pub field: RequestField,
    pub reason: String,
}

impl RequestRefusal {
    fn new(field: RequestField, reason: impl Into<String>) -> Self {
        Self {
            field,
            reason: reason.into(),
        }
    }
}

impl fmt::Display for RequestRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl std::error::Error for RequestRefusal {}

/// Headers that have an option of their own, by lowercase name.
const OWN_OPTION: [(&str, &str); 3] = [
    ("cookie", "cookies"),
    ("user-agent", "userAgent"),
    ("referer", "referrer"),
];

/// Headers Bitwire or the connection sets itself, by lowercase name.
const SET_BY_BITWIRE: [&str; 14] = [
    "host",
    "range",
    "if-range",
    "accept-encoding",
    "want-repr-digest",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "te",
    "trailer",
    "upgrade",
    "proxy-authorization",
    "proxy-connection",
];

/// Refuses a context the HTTP adapter could not send as given.
pub fn check(context: &RequestContext) -> Result<(), RequestRefusal> {
    for (name, value) in &context.headers {
        check_header(name, value.expose())?;
    }
    if let Some(cookies) = &context.cookies {
        check_filled(RequestField::Cookies, "cookies", cookies.expose())?;
    }
    if let Some(user_agent) = &context.user_agent {
        check_filled(RequestField::UserAgent, "the user agent", user_agent)?;
    }
    context.referrer.as_ref().map_or(Ok(()), check_referrer)
}

/// Reads `text` as a referrer, without the fragment, which browsers never send.
pub fn referrer(text: &str) -> Result<Url, RequestRefusal> {
    let mut url = Url::parse(text.trim())
        .map_err(|_| RequestRefusal::new(RequestField::Referrer, "the referrer is not a URL"))?;
    url.set_fragment(None);
    check_referrer(&url)?;
    Ok(url)
}

fn check_referrer(url: &Url) -> Result<(), RequestRefusal> {
    let refuse = |reason: &str| Err(RequestRefusal::new(RequestField::Referrer, reason));
    if !matches!(url.scheme(), "http" | "https") {
        return refuse("the referrer must be an http or https URL");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return refuse("the referrer must not hold a user name or password");
    }
    Ok(())
}

fn check_header(name: &str, value: &str) -> Result<(), RequestRefusal> {
    let refuse = |reason: String| Err(RequestRefusal::new(RequestField::Headers, reason));
    if name.is_empty() || !name.bytes().all(is_token) {
        return refuse("a header name may hold only letters, digits, and !#$%&'*+-.^_`|~".to_owned());
    }
    let lowercase = name.to_ascii_lowercase();
    if let Some((_, option)) = OWN_OPTION.iter().find(|(header, _)| *header == lowercase) {
        return refuse(format!("the {name} header is set with the {option} option"));
    }
    if SET_BY_BITWIRE.contains(&lowercase.as_str()) {
        return refuse(format!("the {name} header is set by Bitwire"));
    }
    check_printable(RequestField::Headers, &format!("the {name} header"), value)
}

fn check_filled(field: RequestField, what: &str, value: &str) -> Result<(), RequestRefusal> {
    if value.trim().is_empty() {
        return Err(RequestRefusal::new(field, format!("{what} must not be empty")));
    }
    check_printable(field, what, value)
}

fn check_printable(field: RequestField, what: &str, value: &str) -> Result<(), RequestRefusal> {
    if value.bytes().all(is_printable) {
        return Ok(());
    }
    Err(RequestRefusal::new(
        field,
        format!("{what} may hold only printable ASCII characters"),
    ))
}

fn is_printable(byte: u8) -> bool {
    byte == b'\t' || (0x20..=0x7e).contains(&byte)
}

/// A `tchar` of RFC 9110 §5.6.2.
fn is_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}
