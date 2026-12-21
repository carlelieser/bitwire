use std::fmt;
use std::time::Duration;

use crate::job::JobErrorKind;

/// How the core retries after an adapter error. Retry policy lives in the
/// core, so adapters only classify (ARCHITECTURE §6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    /// Back off and retry the same source.
    Transient,
    /// Retry the same source after the given delay (`Retry-After`).
    TransientAfter(Duration),
    /// Demote this source and try another.
    ChangeSource,
    /// Do not retry; the job fails.
    Fatal,
}

/// An adapter error: what the job fails with if retries run out, and how to retry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterFailure {
    pub kind: JobErrorKind,
    pub retry: Retry,
    pub message: String,
}

impl AdapterFailure {
    pub fn new(kind: JobErrorKind, retry: Retry, message: impl Into<String>) -> Self {
        Self {
            kind,
            retry,
            message: message.into(),
        }
    }

    pub fn is_retryable(&self) -> bool {
        self.retry != Retry::Fatal
    }
}

/// The message alone: `kind` and `retry` are fields of their own.
impl fmt::Display for AdapterFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

/// A declarative form an adapter needs answered before it can continue
/// (`needs-input`, PLUGINS §5.5). The job pauses with `input_required`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputForm(pub String);
