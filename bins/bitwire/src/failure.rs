//! A command that did not succeed: `error: {message}`, optionally
//! `hint: {fix}`, and the exit status (FEATURES F-5.2 *Conventions*).

use std::io;

use bw_core::api::{ErrorData, ErrorKind};
use bw_rpc_client::ClientError;

use crate::exit::{self, Ended};

#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    pub hint: Option<String>,
    pub code: u8,
}

impl Failure {
    pub fn new(code: u8, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: None,
            code,
        }
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The result could not be written to stdout.
    pub fn unwritten(error: &io::Error) -> Self {
        Self::new(exit::FAILURE, format!("Bitwire can't write its output: {error}"))
    }

    /// No engine listens, and `--no-spawn` says not to start one.
    pub fn engine_unavailable() -> Self {
        Self::new(exit::ENGINE_UNAVAILABLE, "Bitwire engine isn't running.")
            .hint("run the command without --no-spawn to start it.")
    }
}

/// What a failed call ended the command as (`exit::status` gives its
/// exit status): a connection that failed or went silent leaves the engine
/// unavailable; a value or reference the engine refuses is the person's to
/// change; any other failure is another typed error.
fn ended(error: &ClientError) -> Ended {
    let ClientError::Rpc(rpc) = error else {
        return match error {
            ClientError::Io(_) => Ended::Unreachable,
            _ => Ended::Other,
        };
    };
    let data = serde_json::from_value::<ErrorData>(rpc.data.clone()).ok();
    match data.map(|data| data.kind) {
        Some(ErrorKind::InvalidInput | ErrorKind::InvalidParams | ErrorKind::NotFound) => Ended::Refused,
        _ => Ended::Other,
    }
}

/// The wording is the engine's reason; a connection says what failed.
impl From<ClientError> for Failure {
    fn from(error: ClientError) -> Self {
        let message = match &error {
            ClientError::Io(io) if io.kind() != io::ErrorKind::TimedOut => {
                format!("the connection to the engine failed: {io}")
            }
            ClientError::Io(io) => io.to_string(),
            other => other.to_string(),
        };
        Self::new(exit::status(ended(&error)), message)
    }
}
