//! A command that did not succeed: `error: {message}`, optionally
//! `hint: {fix}`, and the exit status (FEATURES F-5.2 *Conventions*).

use std::io;

use bw_core::api::ErrorKind;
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

    /// The engine can't be reached, or ended the hello.
    pub fn unreachable(message: impl Into<String>) -> Self {
        Self::new(exit::status(Ended::Unreachable), message)
    }

    /// A value or reference the command can't take.
    pub fn refused(message: impl Into<String>) -> Self {
        Self::new(exit::status(Ended::Refused), message)
    }

    /// A hello the engine answered with an error or with no hello: the
    /// engine is unavailable to this client, whatever the error's kind.
    pub fn at_hello(error: &ClientError) -> Self {
        Self::unreachable(error.to_string())
    }

    /// No engine listens, and `--no-spawn` says not to start one.
    pub fn engine_unavailable() -> Self {
        Self::unreachable("Bitwire engine isn't running.")
            .hint("run the command without --no-spawn to start it.")
    }

    pub fn is_unreachable(&self) -> bool {
        self.code == exit::status(Ended::Unreachable)
    }
}

/// What a failed call ended the command as (`exit::status` gives its
/// exit status): a connection that failed or went silent leaves the engine
/// unavailable; a value, link or reference the engine refuses is the
/// person's to change; any other failure is another typed error.
fn ended(error: &ClientError) -> Ended {
    match error {
        ClientError::Io(_) | ClientError::NotSent(_) => Ended::Unreachable,
        ClientError::Rpc(rpc) => match rpc.kind() {
            Some(
                ErrorKind::InvalidInput
                | ErrorKind::InvalidParams
                | ErrorKind::NotFound
                | ErrorKind::UnsupportedLocator,
            ) => Ended::Refused,
            _ => Ended::Other,
        },
        _ => Ended::Other,
    }
}

fn is_no_space(error: &ClientError) -> bool {
    let ClientError::Rpc(rpc) = error else {
        return false;
    };
    rpc.data.get("storage").and_then(serde_json::Value::as_str) == Some("no_space")
}

/// The wording is the engine's reason; a connection says what failed.
impl From<ClientError> for Failure {
    fn from(error: ClientError) -> Self {
        let message = match &error {
            ClientError::Io(io) | ClientError::NotSent(io) if io.kind() != io::ErrorKind::TimedOut => {
                format!("the connection to the engine failed: {io}")
            }
            ClientError::Io(io) | ClientError::NotSent(io) => io.to_string(),
            other => other.to_string(),
        };
        let failure = Self::new(exit::status(ended(&error)), message);
        if is_no_space(&error) {
            return failure.hint("free some space on it, then try again.");
        }
        failure
    }
}
