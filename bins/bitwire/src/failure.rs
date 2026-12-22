//! A command that did not succeed: `error: {message}`, optionally
//! `hint: {fix}`, and the exit status (FEATURES F-5.2 *Conventions*).

use std::io;

use bw_rpc_client::ClientError;

use crate::exit;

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

/// A connection that failed or went silent leaves the engine unavailable;
/// any other failure is the engine's to word.
impl From<ClientError> for Failure {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Io(error) if error.kind() == io::ErrorKind::TimedOut => {
                Self::new(exit::ENGINE_UNAVAILABLE, error.to_string())
            }
            ClientError::Io(error) => Self::new(
                exit::ENGINE_UNAVAILABLE,
                format!("the connection to the engine failed: {error}"),
            ),
            other => Self::new(exit::FAILURE, other.to_string()),
        }
    }
}
