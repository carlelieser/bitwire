//! What a job's request context may hold (F-2.6): header names are tokens,
//! values are printable ASCII, the headers Bitwire sets stay its own, and a
//! referrer is a plain `http` or `https` URL. Each value holds at most
//! [`MAX_VALUE_BYTES`], all of them together [`MAX_TOTAL_BYTES`], and there
//! are at most [`MAX_HEADERS`] headers. A refusal names the option, and a
//! header by its place in `headers`, never by its name or value.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::locator::Locator;
use crate::request::{Referrer, RequestContext};

/// The per-job option a refusal is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum RequestField {
    Headers,
    Cookies,
    UserAgent,
    Referrer,
    MaxConnections,
    Conflict,
}

impl RequestField {
    /// The option's name in the params.
    pub fn name(self) -> &'static str {
        match self {
            Self::Headers => "headers",
            Self::Cookies => "cookies",
            Self::UserAgent => "userAgent",
            Self::Referrer => "referrer",
            Self::MaxConnections => "maxConnections",
            Self::Conflict => "conflict",
        }
    }
}

/// Why a request option was refused, and where it is: `path` starts at the
/// options object, such as `headers[2].value`.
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

    /// The same refusal with `prefix`, the path of the options object in
    /// the params, before its path.
    #[must_use]
    pub fn within(mut self, prefix: &str) -> Self {
        self.path = format!("{prefix}.{}", self.path);
        self
    }

    fn at_header(mut self, index: usize, part: &str) -> Self {
        self.path = format!("headers[{index}].{part}");
        self
    }
}

impl fmt::Display for RequestRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl std::error::Error for RequestRefusal {}

/// The most bytes one header value, the cookies, the user agent, or the
/// referrer may hold.
pub const MAX_VALUE_BYTES: usize = 8 * 1024;
/// The most bytes the options may hold together, header names included.
pub const MAX_TOTAL_BYTES: usize = 64 * 1024;
/// The most extra headers a job may send.
pub const MAX_HEADERS: usize = 64;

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

/// Headers that make a server answer without the file, or wait before it,
/// by lowercase name.
const CONDITIONAL: [&str; 5] = [
    "if-none-match",
    "if-modified-since",
    "if-match",
    "if-unmodified-since",
    "expect",
];

/// Refuses a context the HTTP adapter could not send as given.
pub fn check(context: &RequestContext) -> Result<(), RequestRefusal> {
    if context.headers.len() > MAX_HEADERS {
        let reason = format!("at most {MAX_HEADERS} headers may be given");
        return Err(RequestRefusal::new(RequestField::Headers, reason));
    }
    for (index, (name, value)) in context.headers.iter().enumerate() {
        check_header(index, name, value.expose())?;
    }
    check_total(context)?;
    if let Some(cookies) = &context.cookies {
        check_filled(RequestField::Cookies, "cookies", cookies.expose())?;
    }
    if let Some(user_agent) = &context.user_agent {
        check_filled(RequestField::UserAgent, "the user agent", user_agent)?;
    }
    context.referrer.as_deref().map_or(Ok(()), check_referrer)
}

/// Refuses cookies or headers given once for several inputs when the
/// inputs that take them are on more than one origin (scheme, host, and
/// port), so no site gets another's secrets; cookies are checked first.
/// `takes(index, field)` says whether `inputs[index]` takes the shared
/// `field` rather than its own. A magnet or file is an origin of its own.
pub fn check_one_origin(
    shared: &RequestContext,
    inputs: &[Locator],
    takes: impl Fn(usize, RequestField) -> bool,
) -> Result<(), RequestRefusal> {
    let secrets = [
        (RequestField::Cookies, shared.cookies.is_some()),
        (RequestField::Headers, !shared.headers.is_empty()),
    ];
    for (field, _) in secrets.into_iter().filter(|(_, is_given)| *is_given) {
        let mut origins = inputs
            .iter()
            .enumerate()
            .filter(|(index, _)| takes(*index, field))
            .map(|(_, input)| input.origin());
        let first = origins.next();
        if origins.any(|origin| Some(origin) != first) {
            let reason = format!(
                "the shared {} would reach more than one site; give each input its own",
                field.name()
            );
            return Err(RequestRefusal::new(field, reason));
        }
    }
    Ok(())
}

/// Reads `text` as a referrer, without the fragment, which browsers never send.
pub fn referrer(text: &str) -> Result<Referrer, RequestRefusal> {
    let mut url = Url::parse(text.trim())
        .map_err(|_| RequestRefusal::new(RequestField::Referrer, "the referrer is not a URL"))?;
    url.set_fragment(None);
    check_referrer(&url)?;
    Ok(Referrer::new(url))
}

/// Refuses options that hold more than [`MAX_TOTAL_BYTES`] together; only
/// headers can get there, as each other option is one value.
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
    let total = headers.sum::<usize>() + cookies + user_agent + referrer;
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

/// Refuses the header at `index`, with a path to its `name` or `value`.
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

fn check_filled(field: RequestField, what: &str, value: &str) -> Result<(), RequestRefusal> {
    if value.trim().is_empty() {
        return Err(RequestRefusal::new(field, format!("{what} must not be empty")));
    }
    check_printable(field, what, value)
}

fn check_length(field: RequestField, what: &str, value: &str) -> Result<(), RequestRefusal> {
    if value.len() <= MAX_VALUE_BYTES {
        return Ok(());
    }
    let reason = format!("{what} may hold at most {} KiB", MAX_VALUE_BYTES / 1024);
    Err(RequestRefusal::new(field, reason))
}

fn check_printable(field: RequestField, what: &str, value: &str) -> Result<(), RequestRefusal> {
    check_length(field, what, value)?;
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
