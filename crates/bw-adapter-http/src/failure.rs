//! Classifying HTTP statuses and transport errors for retry decisions
//! (ARCHITECTURE §7.3, §12.1).

use std::error::Error;
use std::time::{Duration, SystemTime};

use http::{HeaderMap, StatusCode, header};
use url::Url;

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, FailureDetail, Retry};
use bw_core::text_bounds::MAX_HOST_BYTES;
use bw_core::units::format_duration;
use rustls::{CertificateError, OtherError};

use crate::proxy::{self, ProxyFailure};
use crate::resolver::Unresolved;

/// The failure for a non-success status from `url`.
pub(crate) fn from_status(url: &Url, status: StatusCode, headers: &HeaderMap) -> AdapterFailure {
    let (kind, retry) = match status {
        StatusCode::UNAUTHORIZED | StatusCode::PROXY_AUTHENTICATION_REQUIRED => {
            (JobErrorKind::AuthRequired, Retry::Fatal)
        }
        StatusCode::FORBIDDEN | StatusCode::GONE => (JobErrorKind::LinkExpired, Retry::Fatal),
        StatusCode::NOT_FOUND => (JobErrorKind::NoSource, Retry::ChangeSource),
        StatusCode::RANGE_NOT_SATISFIABLE => (JobErrorKind::RemoteChanged, Retry::Fatal),
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
            (JobErrorKind::HttpStatus, retry_after(headers))
        }
        status if status.is_server_error() => (JobErrorKind::HttpStatus, Retry::Transient),
        _ => (JobErrorKind::HttpStatus, Retry::Fatal),
    };
    AdapterFailure::new(kind, retry, format!("{} answered {status}", host(url))).with_status(status.as_u16())
}

/// `Retry-After` as seconds or an HTTP date; plain backoff without it.
fn retry_after(headers: &HeaderMap) -> Retry {
    let Some(value) = headers
        .get(header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
    else {
        return Retry::Transient;
    };
    let delay = value
        .trim()
        .parse::<u64>()
        .map(Duration::from_secs)
        .ok()
        .or_else(|| {
            let at = httpdate::parse_http_date(value).ok()?;
            Some(at.duration_since(SystemTime::now()).unwrap_or_default())
        });
    delay.map_or(Retry::Transient, Retry::TransientAfter)
}

/// The failure for a request to `url` that got no response.
pub(crate) fn from_transport(url: &Url, error: &(dyn Error + 'static)) -> AdapterFailure {
    if let Some(proxy) = find::<ProxyFailure>(error) {
        let message = format!("request to {} failed: {}", host(url), chain(proxy));
        let failure = proxy::as_failure(proxy, message);
        return match proxy {
            ProxyFailure::Unreachable(_) => {
                failure.with_reply_message(format!("request to {} failed: {proxy}", host(url)))
            }
            _ => failure,
        };
    }
    if let Some(tls) = find::<rustls::Error>(error) {
        return tls_failure(url, error, tls);
    }
    let failure = AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        format!("request to {} failed: {}", host(url), chain(error)),
    );
    match find::<Unresolved>(error) {
        Some(_) => failure.with_detail(FailureDetail::UnresolvedHost),
        None => failure,
    }
}

/// A failed handshake with `url`. A withdrawn certificate, or one whose
/// withdrawal could not be checked, is worded without the verifier's
/// text (P-164).
fn tls_failure(url: &Url, error: &(dyn Error + 'static), tls: &rustls::Error) -> AdapterFailure {
    let worded = |message: String, detail| {
        AdapterFailure::new(JobErrorKind::Tls, Retry::Fatal, message).with_detail(detail)
    };
    if is_revoked(tls) {
        let message = format!(
            "the certificate of {} was withdrawn by the authority that issued it",
            host(url)
        );
        return worded(message, FailureDetail::RevokedCertificate);
    }
    if is_revocation_unknown(tls) {
        let message = format!(
            "bitwire couldn't check whether the certificate of {} is still valid",
            host(url)
        );
        return worded(message, FailureDetail::RevocationUnknown);
    }
    let failure = AdapterFailure::new(
        JobErrorKind::Tls,
        Retry::Fatal,
        format!("TLS with {} failed: {}", host(url), chain(error)),
    );
    if is_untrusted(tls) {
        return failure.with_detail(FailureDetail::UntrustedCertificate);
    }
    failure
}

/// Windows's `CERT_E_REVOKED` as an OS error, which the platform verifier
/// (0.6.2) leaves untyped (`verification/windows.rs:654-657`); its
/// `CRYPT_E_REVOKED`, Apple's `errSecCertificateRevoked` and webpki's
/// revocation arrive as `Revoked`.
const WINDOWS_REVOKED: &str = " (os error -2146762484)";

/// Whether the issuing authority withdrew the certificate.
pub(crate) fn is_revoked(error: &rustls::Error) -> bool {
    match error {
        rustls::Error::InvalidCertificate(CertificateError::Revoked) => true,
        rustls::Error::InvalidCertificate(CertificateError::Other(other)) => {
            other.to_string().ends_with(WINDOWS_REVOKED)
        }
        _ => false,
    }
}

/// Whether the verifier itself failed the certificate because it could
/// not tell whether it was withdrawn. Only webpki does: Windows's verifier
/// ignores an unknown status (`verification/windows.rs:138-140`) and
/// Apple's sets no revocation policy of its own.
fn is_revocation_unknown(error: &rustls::Error) -> bool {
    matches!(
        error,
        rustls::Error::InvalidCertificate(CertificateError::UnknownRevocationStatus)
    )
}

/// The endings of the refusals the platform verifier (0.6.2) leaves
/// untyped, which say the certificate is not vouched for: Apple's
/// `errSecNotTrusted` after its description (`verification/apple.rs:237`),
/// and Windows's `CERT_E_CHAINING` as an OS error (`verification/windows.rs:655-657`).
const PLATFORM_NOT_TRUSTED: [&str; 2] = [": -67843", " (os error -2146762486)"];

/// Whether the system's trust store, or the roots given, do not vouch for
/// the certificate. Windows (`CERT_E_UNTRUSTEDROOT`) reports that as
/// `UnknownIssuer`, or, for a chain it can't build, `CERT_E_CHAINING`;
/// macOS as `errSecCreateChainFailed` (`UnknownIssuer`)
/// or `errSecNotTrusted`; Linux (webpki) as `UnknownIssuer`, or, for a
/// self-signed certificate marked CA:TRUE as `openssl req -x509` makes it,
/// `CaUsedAsEndEntity`, which no trust store can overcome.
fn is_untrusted(error: &rustls::Error) -> bool {
    match error {
        rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer) => true,
        rustls::Error::InvalidCertificate(CertificateError::Other(other)) => {
            is_ca_as_end_entity(other) || is_platform_not_trusted(other)
        }
        _ => false,
    }
}

fn is_platform_not_trusted(other: &OtherError) -> bool {
    let text = other.to_string();
    PLATFORM_NOT_TRUSTED.iter().any(|ending| text.ends_with(ending))
}

fn is_ca_as_end_entity(other: &OtherError) -> bool {
    matches!(
        other.0.downcast_ref::<webpki::Error>(),
        Some(webpki::Error::CaUsedAsEndEntity)
    )
}

/// `url` sent nothing for `timeout` while a response or body bytes were due.
pub(crate) fn silent(url: &Url, timeout: Duration) -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        format!("{} sent nothing for {}", host(url), format_duration(timeout)),
    )
}

/// The proxy on the way to `url` sent nothing for `timeout` before the
/// connection was made.
pub(crate) fn silent_proxy(url: &Url, timeout: Duration) -> AdapterFailure {
    let message = format!(
        "request to {} failed: {}",
        host(url),
        ProxyFailure::Silent(timeout)
    );
    proxy::as_failure(&ProxyFailure::Silent(timeout), message)
}

/// A hop to a host longer than any name can be: refused before a lookup,
/// which could never resolve it, and without quoting it.
pub(crate) fn host_too_long() -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Fatal,
        format!("the server's name is longer than {MAX_HOST_BYTES} bytes, so no lookup can find it"),
    )
    .with_detail(FailureDetail::UnresolvedHost)
}

/// A hop to `0.0.0.0` or `::`, which names no host: direct it would
/// reach this machine, and through a proxy the proxy's.
pub(crate) fn unspecified_address(url: &Url) -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Fatal,
        format!(
            "{} is an unspecified address, not a host to download from",
            host(url)
        ),
    )
}

pub(crate) fn too_many_redirects(url: &Url) -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::HttpStatus,
        Retry::Fatal,
        format!("{} redirected more than ten times", host(url)),
    )
}

/// A response that does not carry the bytes that were asked for.
pub(crate) fn wrong_response(url: &Url, kind: JobErrorKind, reason: &str) -> AdapterFailure {
    let retry = match kind {
        JobErrorKind::RemoteChanged => Retry::Fatal,
        _ => Retry::ChangeSource,
    };
    AdapterFailure::new(kind, retry, format!("{} {reason}", host(url)))
}

fn host(url: &Url) -> &str {
    url.host_str().unwrap_or("the server")
}

/// The first cause of type `T`, through the io errors that wrap it.
pub(crate) fn find<'a, T: Error + 'static>(error: &'a (dyn Error + 'static)) -> Option<&'a T> {
    causes(error).find_map(|cause| unwrap_io(cause).downcast_ref::<T>())
}

/// What an `io::Error` wraps, through any number of nested ones: its
/// `source()` skips a level, so walking causes alone misses TLS errors.
fn unwrap_io<'a>(mut error: &'a (dyn Error + 'static)) -> &'a (dyn Error + 'static) {
    while let Some(inner) = error
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::get_ref)
    {
        error = inner;
    }
    error
}

fn causes<'a>(error: &'a (dyn Error + 'static)) -> impl Iterator<Item = &'a (dyn Error + 'static)> {
    std::iter::successors(Some(error), |cause: &&'a (dyn Error + 'static)| (*cause).source())
}

fn chain(error: &(dyn Error + 'static)) -> String {
    causes(error)
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}

#[cfg(test)]
mod tests;
