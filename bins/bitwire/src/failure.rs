//! A command that did not succeed: `error: {message}`, optionally
//! `hint: {fix}`, and the exit status (FEATURES F-5.2 *Conventions*).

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

    pub fn engine_unavailable() -> Self {
        Self::new(exit::ENGINE_UNAVAILABLE, "Bitwire engine isn't running.")
            .hint("run 'bitwire engine start'.")
    }
}

/// A broken connection means the engine is gone; any other failure is the
/// engine's to word.
impl From<ClientError> for Failure {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Io(_) => Self::engine_unavailable(),
            other => Self::new(exit::FAILURE, other.to_string()),
        }
    }
}
