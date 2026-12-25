//! Credentials go only to the origin of the job's own input, and never over
//! `http` unless the person allowed it.

mod challenge;
mod digest;
mod sessions;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http::{HeaderMap, HeaderValue, StatusCode};
use url::Url;
use zeroize::Zeroizing;

use bw_core::bounded::OriginText;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, AuthChallenge, AuthScheme, FailureDetail, Retry};
use bw_core::request::{Credentials, Login};
use bw_core::request_rules;

use self::challenge::Challenge;
use self::digest::DigestChallenge;
pub(crate) use self::sessions::{Session, Sessions};
use crate::request::RequestPlan;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tried {
    Remembered,
    Answered,
    /// A second answer after the server called the first's nonce stale.
    Renewed,
}

pub(crate) fn remembered(plan: &RequestPlan<'_>, url: &Url) -> Result<Option<HeaderValue>, AdapterFailure> {
    let Some(credentials) = sendable(plan, url) else {
        return Ok(None);
    };
    match plan.sessions.get(plan.source, url)? {
        Some(session) => session.authorize(credentials, url),
        None => Ok(None),
    }
}

pub(crate) fn answer(
    plan: &RequestPlan<'_>,
    url: &Url,
    headers: &HeaderMap,
    tried: Tried,
) -> Result<(HeaderValue, Tried), AdapterFailure> {
    let challenges = challenge::read(headers);
    let offered = offered(url, &challenges);
    let needed = || sign_in_failure(url, FailureDetail::SignInNeeded, offered.clone());
    let Some(credentials) = sendable(plan, url) else {
        let detail = match plan.context.credentials {
            Some(_) => FailureDetail::SignInNotSent,
            None => FailureDetail::SignInNeeded,
        };
        return Err(sign_in_failure(url, detail, offered));
    };
    let is_stale = challenges
        .iter()
        .filter_map(DigestChallenge::read)
        .any(|digest| digest.is_stale);
    let next = match tried {
        Tried::Remembered => Tried::Answered,
        Tried::Answered if is_stale => Tried::Renewed,
        Tried::Answered | Tried::Renewed => {
            return Err(sign_in_failure(url, FailureDetail::SignInRejected, offered));
        }
    };
    let session = Session::choose(&credentials.login, &challenges).ok_or_else(needed)?;
    let session = plan.sessions.put(plan.source, url, session)?;
    let value = session.authorize(credentials, url)?.ok_or_else(needed)?;
    Ok((value, next))
}

fn sendable<'a>(plan: &RequestPlan<'a>, url: &Url) -> Option<&'a Credentials> {
    let credentials = plan.context.credentials.as_ref()?;
    let is_bound = plan.context.is_bound_to(plan.url);
    let may_go = is_bound && request_rules::may_send_to(credentials, plan.url, url);
    may_go.then_some(credentials)
}

/// The job's credentials are for its server, never for a proxy.
pub(crate) fn proxy_failure(url: &Url) -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::AuthRequired,
        Retry::Fatal,
        format!("a proxy on the way to {} asked for a sign-in", host(url)),
    )
    .with_status(StatusCode::PROXY_AUTHENTICATION_REQUIRED.as_u16())
    .with_detail(FailureDetail::ProxySignInNeeded)
}

fn sign_in_failure(url: &Url, detail: FailureDetail, challenge: AuthChallenge) -> AdapterFailure {
    let message = match detail {
        FailureDetail::SignInRejected => format!("{} refused the sign-in", host(url)),
        FailureDetail::SignInNotSent => {
            format!(
                "{} asked for a sign-in the job's credentials may not go to",
                host(url)
            )
        }
        _ => format!("{} asked for a sign-in", host(url)),
    };
    AdapterFailure::new(JobErrorKind::AuthRequired, Retry::Fatal, message)
        .with_status(StatusCode::UNAUTHORIZED.as_u16())
        .with_detail(detail)
        .with_challenge(challenge)
}

fn offered(url: &Url, challenges: &[Challenge]) -> AuthChallenge {
    let mut schemes = Vec::new();
    for scheme in challenges
        .iter()
        .filter_map(|challenge| scheme(&challenge.scheme))
    {
        if !schemes.contains(&scheme) {
            schemes.push(scheme);
        }
    }
    let realm = challenges.iter().find_map(|challenge| challenge.param("realm"));
    AuthChallenge {
        origin: OriginText::cut(url.origin().ascii_serialization()),
        schemes,
        realm: realm.and_then(AuthChallenge::shown_realm),
    }
}

fn scheme(name: &str) -> Option<AuthScheme> {
    match name {
        "basic" => Some(AuthScheme::Basic),
        "digest" => Some(AuthScheme::Digest),
        "bearer" => Some(AuthScheme::Bearer),
        _ => None,
    }
}

fn plain(login: &Login) -> Zeroizing<String> {
    match login {
        Login::Password { user_name, password } => {
            let pair = Zeroizing::new(format!("{}:{}", user_name.expose(), password.expose()));
            Zeroizing::new(format!("Basic {}", STANDARD.encode(pair.as_bytes())))
        }
        Login::Bearer(token) => Zeroizing::new(format!("Bearer {}", token.expose())),
    }
}

fn host(url: &Url) -> &str {
    url.host_str().unwrap_or("the server")
}
