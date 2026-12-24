//! Why an engine did not start, as `bitwired` writes it and exits with.
//! It is a log line: a path in it is one of the engine's own, written as
//! the logs write it, and an error beneath it is named by its kind
//! (FEATURES F-7.3).

use bw_core::exit;
use bw_core::own_path::OwnPath;
use bw_core::ports::{StateError, StateErrorKind};
use std::io;

#[derive(Debug)]
pub enum StartError {
    /// Another engine holds the data folder's lock.
    AlreadyRunning(OwnPath),
    Io {
        action: &'static str,
        path: OwnPath,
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
            Self::AlreadyRunning(dir) => write!(formatter, "another engine is already running with {dir}"),
            Self::Io { action, path, source } => {
                write!(formatter, "could not {action} {path}: {}", source.kind())
            }
            Self::State(error) => write!(formatter, "could not open engine state ({:?})", error.kind),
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

pub(crate) fn io_error(action: &'static str, path: OwnPath) -> impl FnOnce(io::Error) -> StartError {
    move |source| StartError::Io { action, path, source }
}
