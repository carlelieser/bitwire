//! What went wrong on the way through a proxy, and how a job fails on it.

use std::error::Error;
use std::fmt;
use std::time::Duration;

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, FailureDetail, Retry};
use bw_core::units::format_duration;

type BoxError = Box<dyn Error + Send + Sync>;

#[derive(Debug)]
pub(crate) enum ProxyFailure {
    /// Refused, not found, or lost before its tunnel was open.
    Unreachable(BoxError),
    /// Manual mode has no host or port, so nothing is reached.
    Unset,
    /// Sent nothing for the read timeout while its tunnel was being made.
    Silent(Duration),
    /// TLS with an `https` proxy failed.
    Tls(BoxError),
    /// It asked for a sign-in, which this version cannot give.
    SignInNeeded,
    /// It would not connect to the target this time: `CONNECT`'s status,
    /// or SOCKS5's reply.
    Refused(String),
    /// It will not connect for a reason no retry changes: `CONNECT`
    /// answered `403`, or SOCKS5 answered "not allowed by ruleset", "command
    /// not supported", "address type not supported", or a method not offered.
    Forbidden(String),
    /// It answered with something other than its protocol.
    Garbled(&'static str),
}

impl ProxyFailure {
    /// A failure to reach the proxy, TLS's own when TLS failed.
    pub(crate) fn reaching(error: impl Into<BoxError>) -> Self {
        let error = error.into();
        if crate::failure::find::<rustls::Error>(&*error).is_some() {
            return Self::Tls(error);
        }
        Self::Unreachable(error)
    }
}

impl fmt::Display for ProxyFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(_) => formatter.write_str("the proxy could not be reached"),
            Self::Unset => formatter.write_str("the manual proxy has no host or port"),
            Self::Silent(timeout) => write!(
                formatter,
                "the proxy sent nothing for {}",
                format_duration(*timeout)
            ),
            Self::Tls(_) => formatter.write_str("TLS with the proxy failed"),
            Self::SignInNeeded => formatter.write_str("the proxy asked for a sign-in"),
            Self::Refused(reason) | Self::Forbidden(reason) => {
                write!(formatter, "the proxy would not connect: {reason}")
            }
            Self::Garbled(reason) => write!(formatter, "the proxy {reason}"),
        }
    }
}

impl Error for ProxyFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unreachable(cause) | Self::Tls(cause) => Some(&**cause),
            _ => None,
        }
    }
}

/// The job's failure for `proxy`; `message` names what failed. Every
/// failure carries a detail that names the proxy, so it is never taken for
/// the target's.
pub(crate) fn as_failure(proxy: &ProxyFailure, message: String) -> AdapterFailure {
    let (kind, retry, detail) = match proxy {
        ProxyFailure::Unreachable(_) | ProxyFailure::Silent(_) => (
            JobErrorKind::Network,
            Retry::Transient,
            FailureDetail::ProxyUnreachable,
        ),
        ProxyFailure::Unset => (
            JobErrorKind::Network,
            Retry::Transient,
            FailureDetail::ProxyNotSet,
        ),
        ProxyFailure::Tls(_) => (JobErrorKind::Tls, Retry::Fatal, FailureDetail::Proxy),
        ProxyFailure::SignInNeeded => (
            JobErrorKind::AuthRequired,
            Retry::Fatal,
            FailureDetail::ProxySignInNeeded,
        ),
        ProxyFailure::Forbidden(_) => (JobErrorKind::Network, Retry::Fatal, FailureDetail::ProxyRefused),
        ProxyFailure::Refused(_) | ProxyFailure::Garbled(_) => (
            JobErrorKind::Network,
            Retry::Transient,
            FailureDetail::ProxyRefused,
        ),
    };
    AdapterFailure::new(kind, retry, message).with_detail(detail)
}
