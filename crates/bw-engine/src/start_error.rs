//! Why an engine did not start, as `bitwired` writes it and exits with.

use std::io;
use std::path::{Path, PathBuf};

use bw_core::exit;
use bw_core::ports::{StateError, StateErrorKind};

#[derive(Debug)]
pub enum StartError {
    /// Another engine holds the data folder's lock.
    AlreadyRunning(PathBuf),
    Io {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    State(StateError),
    /// A settings layer holds a value this engine refuses, `config.toml` is
    /// not TOML, or the managed policy cannot be read; the reason names where.
    Settings(String),
    /// The managed policy cannot be read or holds a value the engine
    /// refuses; the reason names where.
    Policy(String),
    /// An adapter or the application engine could not start.
    Setup(String),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning(dir) => write!(
                formatter,
                "another engine is already running with {}",
                dir.display()
            ),
            Self::Io { action, path, source } => {
                write!(formatter, "could not {action} {}: {source}", path.display())
            }
            Self::State(error) => write!(formatter, "could not open engine state: {error}"),
            Self::Settings(reason) => write!(formatter, "invalid settings: {reason}"),
            Self::Policy(reason) => write!(formatter, "managed policy: {reason}"),
            Self::Setup(reason) => write!(formatter, "could not start the engine: {reason}"),
        }
    }
}

impl StartError {
    /// The exit status `bitwired` ends with for this refusal.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::AlreadyRunning(_) => exit::ALREADY_RUNNING,
            Self::Settings(_) => exit::INVALID_SETTINGS,
            Self::Policy(_) => exit::INVALID_POLICY,
            Self::State(error) if error.kind == StateErrorKind::NewerSchema => exit::NEWER_DATABASE,
            _ => 1,
        }
    }

    /// The refusal as `bitwired` writes it for a client to read: its kind
    /// by the exit status, and the reason without the kind's words.
    pub fn refused(&self) -> exit::Refused {
        let reason = match self {
            Self::Settings(reason) | Self::Policy(reason) => reason.clone(),
            other => other.to_string(),
        };
        exit::Refused {
            kind: exit::Refusal::of_status(i32::from(self.exit_code())),
            reason,
        }
    }
}

impl std::error::Error for StartError {}

pub(crate) fn io_error(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> StartError {
    let path = path.to_owned();
    move |source| StartError::Io { action, path, source }
}
