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
    /// Sent nothing for the read timeout while its tunnel was being made.
    Silent(Duration),
    /// TLS with an `https` proxy failed.
    Tls(BoxError),
    /// It asked for a sign-in, which this version cannot give.
    SignInNeeded,
    /// It would not connect to the target: `CONNECT`'s status, or SOCKS5's
    /// reply.
    Refused(String),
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
            Self::Silent(timeout) => write!(
                formatter,
                "the proxy sent nothing for {}",
                format_duration(*timeout)
            ),
            Self::Tls(_) => formatter.write_str("TLS with the proxy failed"),
            Self::SignInNeeded => formatter.write_str("the proxy asked for a sign-in"),
            Self::Refused(reason) => write!(formatter, "the proxy would not connect: {reason}"),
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

/// The job's failure for `proxy`; `message` names what failed.
pub(crate) fn as_failure(proxy: &ProxyFailure, message: String) -> AdapterFailure {
    match proxy {
        ProxyFailure::Unreachable(_) | ProxyFailure::Silent(_) => {
            AdapterFailure::new(JobErrorKind::Network, Retry::Transient, message)
                .with_detail(FailureDetail::ProxyUnreachable)
        }
        ProxyFailure::Tls(_) => AdapterFailure::new(JobErrorKind::Tls, Retry::Fatal, message),
        ProxyFailure::SignInNeeded => AdapterFailure::new(JobErrorKind::AuthRequired, Retry::Fatal, message)
            .with_detail(FailureDetail::ProxySignInNeeded),
        ProxyFailure::Refused(_) | ProxyFailure::Garbled(_) => {
            AdapterFailure::new(JobErrorKind::Network, Retry::Transient, message)
        }
    }
}
