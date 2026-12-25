//! Why `proxy.setPassword` refused, without the password's text.

use std::fmt;

use bw_core::api::proxy::MAX_PROXY_PASSWORD_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordRefusal {
    Empty,
    /// More than [`MAX_PROXY_PASSWORD_BYTES`].
    TooLong,
    /// `proxy.manual.user` is unset, so no password applies.
    UserNotSet,
}

impl fmt::Display for PasswordRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("password is empty"),
            Self::TooLong => write!(
                formatter,
                "password may hold at most {MAX_PROXY_PASSWORD_BYTES} bytes"
            ),
            Self::UserNotSet => formatter.write_str("proxy.manual.user is not set"),
        }
    }
}
