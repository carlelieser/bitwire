//! Why an engine call made for a window failed, as values the window words
//! itself.

use std::fmt;

use bw_core::api::{ErrorKind, RpcError};
use bw_rpc_client::ClientError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CallFailure {
    /// The engine refused the call; its error as the engine sent it.
    Engine { error: RpcError },
    /// No session is open.
    NotConnected,
    /// The connection closed during the call.
    Closed { cause: String },
    /// The engine's reply was not valid for the call.
    BadReply { cause: String },
}

impl CallFailure {
    /// The engine has nothing under the id the call named, as a job removed since.
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Engine { error } if error.code == ErrorKind::NotFound.code())
    }
}

impl From<ClientError> for CallFailure {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Rpc(error) => Self::Engine { error },
            ClientError::Io(error) => Self::Closed {
                cause: error.to_string(),
            },
            ClientError::Protocol(cause) => Self::BadReply { cause },
        }
    }
}

/// For the shell's own messages, such as the tray's dialog: the same
/// sentences the window gives (FEATURES §5 "Engine errors"), and a refusal's
/// message alone, without its code.
impl fmt::Display for CallFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine { error } => write!(formatter, "{}", error.message),
            Self::NotConnected => write!(formatter, "Bitwire isn't connected to the engine."),
            Self::Closed { cause } => write!(formatter, "The engine connection closed: {cause}."),
            Self::BadReply { cause } => write!(formatter, "The engine's reply made no sense: {cause}."),
        }
    }
}

impl From<CallFailure> for String {
    fn from(failure: CallFailure) -> Self {
        failure.to_string()
    }
}
