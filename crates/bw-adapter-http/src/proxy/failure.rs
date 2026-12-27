use std::error::Error;
use std::fmt;
use std::time::Duration;

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, FailureDetail, Retry};
use bw_core::units::format_duration;

type BoxError = Box<dyn Error + Send + Sync>;

#[derive(Debug)]
pub(crate) enum ProxyFailure {
    Unreachable(BoxError),
    Unset,
    Silent(Duration),
    Tls(BoxError),
    /// It asked for a sign-in, which this version cannot give. The HTTP
    /// status, when the answer was an HTTP one (407); absent for SOCKS5.
    SignInNeeded(Option<u16>),
    /// A refusal; the HTTP status when the answer was an HTTP one.
    Refused(String, Option<u16>),
    /// It will not connect for a reason no retry changes. The HTTP status
    /// when the answer was an HTTP one (403); absent for SOCKS5.
    Forbidden(String, Option<u16>),
    Garbled(&'static str),
}

impl ProxyFailure {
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
            Self::SignInNeeded(_) => formatter.write_str("the proxy asked for a sign-in"),
            Self::Refused(reason, _) | Self::Forbidden(reason, _) => {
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

impl ProxyFailure {
    /// The HTTP status of an HTTP answer (403, 407, …); absent for
    /// transport, SOCKS5 and garbled answers.
    fn http_status(&self) -> Option<u16> {
        match self {
            Self::SignInNeeded(status) | Self::Forbidden(_, status) | Self::Refused(_, status) => *status,
            _ => None,
        }
    }
}

/// Every failure names the proxy, so it is never taken for the target's.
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
        ProxyFailure::SignInNeeded(_) => (
            JobErrorKind::AuthRequired,
            Retry::Fatal,
            FailureDetail::ProxySignInNeeded,
        ),
        ProxyFailure::Forbidden(..) => (JobErrorKind::Network, Retry::Fatal, FailureDetail::ProxyRefused),
        ProxyFailure::Refused(..) | ProxyFailure::Garbled(_) => (
            JobErrorKind::Network,
            Retry::Transient,
            FailureDetail::ProxyRefused,
        ),
    };
    let failure = AdapterFailure::new(kind, retry, message).with_detail(detail);
    match proxy.http_status() {
        Some(status) => failure.with_status(status),
        None => failure,
    }
}
