//! Why an engine call made for a window failed, as values the window words
//! itself.

use std::fmt;

use bw_core::api::settings::{SettingLayer, variable_of};
use bw_core::api::{ErrorData, ErrorKind, MAX_FRAME_LEN, RpcError};
use bw_rpc_client::ClientError;
use serde::{Deserialize, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CallFailure {
    /// The engine refused the call; its error as the engine sent it.
    Engine { error: RpcError },
    /// No session is open.
    NotConnected,
    /// The connection closed: during the call, once `sent`; before it
    /// reached the engine, which did not do it, when not.
    Closed {
        cause: String,
        #[serde(skip)]
        sent: bool,
    },
    /// The engine's reply was not valid for the call.
    BadReply { cause: String },
    /// The call is larger than one message holds; it was not sent, and the
    /// connection stays.
    TooLarge { bytes: u64, limit: u64 },
}

/// What a window is told of its failed call: the failure, and the generation
/// of the connection the call was sent on (ARCHITECTURE §10.1). A call whose
/// connection closed once it was sent is also told `outcome: "unknown"`: the
/// engine may have done it before the connection went (P-122). One never
/// sent is not (A-4).
#[derive(Clone, Debug, PartialEq)]
pub struct Rejection {
    pub failure: CallFailure,
    pub generation: u64,
}

impl Serialize for Rejection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wire<'a> {
            #[serde(flatten)]
            failure: &'a CallFailure,
            generation: u64,
            #[serde(skip_serializing_if = "Option::is_none")]
            outcome: Option<&'static str>,
        }
        let unknown = matches!(self.failure, CallFailure::Closed { sent: true, .. });
        let wire = Wire {
            failure: &self.failure,
            generation: self.generation,
            outcome: unknown.then_some("unknown"),
        };
        wire.serialize(serializer)
    }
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
                sent: true,
            },
            ClientError::NotSent(error) => Self::Closed {
                cause: error.to_string(),
                sent: false,
            },
            ClientError::Protocol(cause) => Self::BadReply { cause },
            ClientError::TooLarge { len } => Self::TooLarge {
                bytes: u64::try_from(len).unwrap_or(u64::MAX),
                limit: MAX_FRAME_LEN as u64,
            },
        }
    }
}

/// For the shell's own messages, such as the tray's dialog: the same
/// sentences the window gives (FEATURES §5 "Engine errors"), and a refusal's
/// message alone, without its code.
impl fmt::Display for CallFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine { error } => match locked_wording(error) {
                Some(wording) => formatter.write_str(&wording),
                None => formatter.write_str(&error.message),
            },
            Self::NotConnected => write!(formatter, "Bitwire isn't connected to the engine."),
            Self::Closed { cause, .. } => write!(formatter, "The engine connection closed: {cause}."),
            Self::BadReply { cause } => write!(formatter, "The engine's reply made no sense: {cause}."),
            Self::TooLarge { bytes, limit } => write!(
                formatter,
                "This is too much to send to the engine at once: {}, more than the {} it takes.",
                mebibytes(*bytes),
                mebibytes(*limit)
            ),
        }
    }
}

/// `bytes` in MiB to one decimal, as the window writes them.
fn mebibytes(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

/// The window's words for a refused change of a setting a variable, a flag,
/// or the managed policy fixes, from `data.locked` alone
/// (apps/ui/src/engine/locked.ts).
fn locked_wording(error: &RpcError) -> Option<String> {
    let locked = serde_json::from_value::<ErrorData>(error.data.clone())
        .ok()?
        .locked?;
    match locked.layer {
        SettingLayer::Environment => Some(format!("Set by the {} variable.", variable_of(&locked.key))),
        SettingLayer::Flag => Some("Set by the --set flag the engine started with.".to_owned()),
        SettingLayer::Policy => Some("Set by your organization's policy.".to_owned()),
        _ => None,
    }
}

impl From<CallFailure> for String {
    fn from(failure: CallFailure) -> Self {
        failure.to_string()
    }
}
