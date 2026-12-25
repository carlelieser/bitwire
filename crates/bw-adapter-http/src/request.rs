//! Building one HTTP request from a job's request context.

use std::ops::Range;
use std::time::{Duration, UNIX_EPOCH};

use bytes::Bytes;
use http::{HeaderName, HeaderValue, Request, header};
use http_body_util::Empty;
use url::Url;

use bw_core::ids::SourceId;
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, Retry};
use bw_core::request::{RangeRequest, RequestContext};
use bw_core::validator::Validator;

use crate::auth::Sessions;

const USER_AGENT: &str = concat!("Bitwire/", env!("CARGO_PKG_VERSION"));
/// Asks for whole-file digests and digests of each response's content
/// (RFC 9530), SHA-256 preferred.
const WANT_DIGEST: &str = "sha-256=10, sha-512=5";

/// What to ask a source for.
pub(crate) struct RequestPlan<'a> {
    pub url: &'a Url,
    pub context: &'a RequestContext,
    pub range: Range<u64>,
    pub validator: Option<&'a Validator>,
    pub insecure_hosts: &'a InsecureHosts,
    pub source: SourceId,
    /// How each source's origin asked for a sign-in last.
    pub sessions: &'a Sessions,
}

/// The request for `plan` sent to `url`, a redirect target or the original.
/// Cookies and extra headers go only to the origin (scheme, host, and
/// port) the context binds them to, so neither a redirect nor a new link
/// carries them to another server. The referrer follows [`referer_for`].
/// `authorization`, a sign-in the caller checked may go to `url`, replaces
/// any `Authorization` among the headers. The target never holds a user
/// name or password (RFC 9110 §4.2.4), which a proxy would otherwise read
/// in a request in absolute form.
pub(crate) fn build(
    plan: &RequestPlan<'_>,
    url: &Url,
    authorization: Option<&HeaderValue>,
) -> Result<Request<Empty<Bytes>>, AdapterFailure> {
    let mut builder = Request::get(without_login(url).as_str())
        .header(header::ACCEPT_ENCODING, "identity")
        .header("want-repr-digest", WANT_DIGEST)
        .header("want-content-digest", WANT_DIGEST)
        .header(header::RANGE, range_header(&plan.range))
        .header(
            header::USER_AGENT,
            plan.context.user_agent.as_deref().unwrap_or(USER_AGENT),
        );
    if let Some(validator) = plan.validator.and_then(if_range) {
        builder = builder.header(header::IF_RANGE, validator);
    }
    if let Some(referer) = plan
        .context
        .referrer
        .as_ref()
        .and_then(|referrer| referer_for(referrer, url))
    {
        builder = builder.header(header::REFERER, referer);
    }
    let headers = builder.headers_mut().expect("static headers are valid");
    if plan.context.is_bound_to(url) {
        add_secrets(headers, plan.context).map_err(|what| invalid(url, &what))?;
    }
    if let Some(authorization) = authorization {
        headers.insert(header::AUTHORIZATION, authorization.clone());
    }
    builder
        .body(Empty::new())
        .map_err(|_| invalid(url, "an invalid request"))
}

/// The `Referer` a browser sends to `url` under its default policy,
/// `strict-origin-when-cross-origin`: the whole referrer to its own origin,
/// only its origin to any other, and nothing from `https` to `http`.
fn referer_for(referrer: &Url, url: &Url) -> Option<String> {
    let is_downgrade = referrer.scheme() == "https" && url.scheme() != "https";
    if is_downgrade {
        return None;
    }
    if referrer.origin() == url.origin() {
        return Some(referrer.as_str().to_owned());
    }
    Some(format!("{}/", referrer.origin().ascii_serialization()))
}

fn range_header(range: &Range<u64>) -> String {
    if range.end == RangeRequest::OPEN_END {
        format!("bytes={}-", range.start)
    } else {
        format!("bytes={}-{}", range.start, range.end.saturating_sub(1))
    }
}

fn if_range(validator: &Validator) -> Option<String> {
    match validator {
        Validator::StrongEtag(tag) => Some(tag.clone()),
        Validator::LastModified(timestamp) => {
            let seconds = u64::try_from(timestamp.0).ok()?;
            Some(httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_secs(seconds)))
        }
        Validator::InfoHash(_) | Validator::Opaque(_) => None,
    }
}

/// Adds the cookie and extra headers; on failure says which was invalid,
/// a header by its place in `headers`, never by its name.
fn add_secrets(headers: &mut http::HeaderMap, context: &RequestContext) -> Result<(), String> {
    if let Some(cookies) = &context.cookies {
        let mut value = HeaderValue::from_str(cookies.expose()).map_err(|_| "invalid cookies".to_owned())?;
        value.set_sensitive(true);
        headers.insert(header::COOKIE, value);
    }
    for (index, (name, value)) in context.headers.iter().enumerate() {
        let invalid = || format!("an invalid headers[{index}]");
        let header_name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| invalid())?;
        let mut header_value = HeaderValue::from_str(value.expose()).map_err(|_| invalid())?;
        header_value.set_sensitive(true);
        headers.append(header_name, header_value);
    }
    Ok(())
}

fn invalid(url: &Url, what: &str) -> AdapterFailure {
    let host = url.host_str().unwrap_or("");
    AdapterFailure::new(
        JobErrorKind::HttpStatus,
        Retry::Fatal,
        format!("request to {host} has {what}"),
    )
}

/// `url` without its user name and password.
fn without_login(url: &Url) -> Url {
    let mut bare = url.clone();
    // Only a URL with a host holds a login, and such a URL can drop it.
    let _ = bare.set_username("");
    let _ = bare.set_password(None);
    bare
}
