//! A refusal names a header by its place, as its name or value may be secret.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use self::values::{check_filled, check_length, check_printable, is_token};
use crate::request::{Referrer, RequestContext, SecretKind};

mod credentials;
mod origins;
mod values;

pub use self::credentials::{check_sent_to, may_send_to, take_login};
pub use self::origins::{check_moved, check_one_origin};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum RequestField {
    Headers,
    Cookies,
    UserAgent,
    Referrer,
    MaxConnections,
    Conflict,
    Credentials,
    Answers,
}

impl RequestField {
    pub fn name(self) -> &'static str {
        match self {
            Self::Headers => "headers",
            Self::Cookies => "cookies",
            Self::UserAgent => "userAgent",
            Self::Referrer => "referrer",
            Self::MaxConnections => "maxConnections",
            Self::Conflict => "conflict",
            Self::Credentials => "credentials",
            Self::Answers => "answers",
        }
    }
}

impl From<SecretKind> for RequestField {
    fn from(kind: SecretKind) -> Self {
        match kind {
            SecretKind::Cookies => Self::Cookies,
            SecretKind::Headers => Self::Headers,
            SecretKind::Credentials => Self::Credentials,
            SecretKind::Answers => Self::Answers,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestRefusal {
    pub field: RequestField,
    pub path: String,
    pub reason: String,
}

impl RequestRefusal {
    pub fn new(field: RequestField, reason: impl Into<String>) -> Self {
        Self {
            field,
            path: field.name().to_owned(),
            reason: reason.into(),
        }
    }

    #[must_use]
    pub fn within(mut self, prefix: &str) -> Self {
        self.path = format!("{prefix}.{}", self.path);
        self
    }

    fn at_header(self, index: usize, part: &str) -> Self {
        self.at(&format!("headers[{index}].{part}"))
    }

    #[must_use]
    pub fn at(mut self, path: &str) -> Self {
        path.clone_into(&mut self.path);
        self
    }
}

impl fmt::Display for RequestRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl std::error::Error for RequestRefusal {}

pub const MAX_VALUE_BYTES: usize = 8 * 1024;
pub const MAX_TOTAL_BYTES: usize = 64 * 1024;
pub const MAX_HEADERS: usize = 64;

const OWN_OPTION: [(&str, &str); 3] = [
    ("cookie", "cookies"),
    ("user-agent", "userAgent"),
    ("referer", "referrer"),
];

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

const CONDITIONAL: [&str; 5] = [
    "if-none-match",
    "if-modified-since",
    "if-match",
    "if-unmodified-since",
    "expect",
];

pub fn check(context: &RequestContext) -> Result<(), RequestRefusal> {
    if context.headers.len() > MAX_HEADERS {
        let reason = format!("at most {MAX_HEADERS} headers may be given");
        return Err(RequestRefusal::new(RequestField::Headers, reason));
    }
    for (index, (name, value)) in context.headers.iter().enumerate() {
        check_header(index, name, value.expose())?;
    }
    check_total(context)?;
    if let Some(given) = &context.credentials {
        credentials::check(given)?;
    }
    if let Some(cookies) = &context.cookies {
        check_filled(RequestField::Cookies, "cookies", cookies.expose())?;
    }
    if let Some(user_agent) = &context.user_agent {
        check_filled(RequestField::UserAgent, "the user agent", user_agent)?;
    }
    context.referrer.as_deref().map_or(Ok(()), check_referrer)
}

/// Browsers never send the fragment.
pub fn referrer(text: &str) -> Result<Referrer, RequestRefusal> {
    let mut url = Url::parse(text.trim())
        .map_err(|_| RequestRefusal::new(RequestField::Referrer, "the referrer is not a URL"))?;
    url.set_fragment(None);
    check_referrer(&url)?;
    Ok(Referrer::new(url))
}

/// Only headers can get past it, as each other option holds at most two values.
fn check_total(context: &RequestContext) -> Result<(), RequestRefusal> {
    let headers = context
        .headers
        .iter()
        .map(|(name, value)| name.len() + value.expose().len());
    let cookies = context
        .cookies
        .as_ref()
        .map_or(0, |cookies| cookies.expose().len());
    let user_agent = context.user_agent.as_ref().map_or(0, String::len);
    let referrer = context.referrer.as_ref().map_or(0, |url| url.as_str().len());
    let login = context.credentials.as_ref().map_or(0, credentials::length);
    let total = headers.sum::<usize>() + cookies + user_agent + referrer + login;
    if total <= MAX_TOTAL_BYTES {
        return Ok(());
    }
    let reason = format!(
        "the request options may hold at most {} KiB together",
        MAX_TOTAL_BYTES / 1024
    );
    Err(RequestRefusal::new(RequestField::Headers, reason))
}

fn check_referrer(url: &Url) -> Result<(), RequestRefusal> {
    let refuse = |reason: &str| Err(RequestRefusal::new(RequestField::Referrer, reason));
    check_length(RequestField::Referrer, "the referrer", url.as_str())?;
    if !matches!(url.scheme(), "http" | "https") {
        return refuse("the referrer must be an http or https URL");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return refuse("the referrer must not hold a user name or password");
    }
    Ok(())
}

fn check_header(index: usize, name: &str, value: &str) -> Result<(), RequestRefusal> {
    let header = format!("headers[{index}]");
    let refuse =
        |reason: String| Err(RequestRefusal::new(RequestField::Headers, reason).at_header(index, "name"));
    if name.is_empty() || !name.bytes().all(is_token) {
        return refuse(format!(
            "the name of {header} may hold only letters, digits, and !#$%&'*+-.^_`|~"
        ));
    }
    let lowercase = name.to_ascii_lowercase();
    if let Some((_, option)) = OWN_OPTION.iter().find(|(own, _)| *own == lowercase) {
        return refuse(format!("{header} is set with the {option} option"));
    }
    if SET_BY_BITWIRE.contains(&lowercase.as_str()) {
        return refuse(format!("{header} is set by Bitwire"));
    }
    if CONDITIONAL.contains(&lowercase.as_str()) {
        return refuse(format!("{header} would keep the file from being sent"));
    }
    check_printable(RequestField::Headers, &header, value)
        .map_err(|refusal| refusal.at_header(index, "value"))
}
