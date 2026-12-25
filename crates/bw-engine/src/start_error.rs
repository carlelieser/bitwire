//! Why an engine did not start, each cause apart, with the exit status
//! `bitwired` ends with for it and the refusal it marks for a client.

use std::io;
use std::path::{Path, PathBuf};

use bw_core::exit;
use bw_core::ports::{StateError, StateErrorKind};

use crate::data_folder::FolderRefusal;

#[derive(Debug)]
pub enum StartError {
    /// Another engine holds the data folder's lock.
    AlreadyRunning(PathBuf),
    /// The data folder is another user's, or cannot be kept owner-only;
    /// `path` is the one asked for, shown only to a person.
    DataFolder {
        path: PathBuf,
        refusal: FolderRefusal,
    },
    /// The data folder could not be made, or its protection had; `path`
    /// is the one asked for, shown only to a person.
    DataFolderNotMade {
        path: PathBuf,
        source: io::Error,
    },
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
            Self::AlreadyRunning(_) => {
                formatter.write_str("another engine is already running with the data folder")
            }
            Self::DataFolder { refusal, .. } => formatter.write_str(&refusal.role_text()),
            Self::DataFolderNotMade { source, .. } => {
                write!(formatter, "could not create the data folder: {source}")
            }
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
            Self::DataFolder { refusal, .. } => refusal.exit_code(),
            Self::State(error) if error.kind == StateErrorKind::NewerSchema => exit::NEWER_DATABASE,
            _ => 1,
        }
    }

    /// The refusal as `bitwired` writes it for a client to read: its kind
    /// by the exit status, and the reason without the kind's words.
    pub fn refused(&self) -> exit::Refused {
        let reason = match self {
            Self::Settings(reason) | Self::Policy(reason) => reason.clone(),
            Self::DataFolder { refusal, .. } => refusal.reason(),
            other => other.to_string(),
        };
        exit::Refused {
            kind: exit::Refusal::of_status(i32::from(self.exit_code())),
            reason,
        }
    }
}

impl StartError {
    /// The refusal as `bitwired` says it on stderr. The data folder is
    /// named only when stderr is a terminal, a person who started
    /// `bitwired` themselves (and who may keep that terminal as a log, their
    /// own choice); collected by a service manager it is a log, so the
    /// folder is named by its role (A-76, A-140).
    pub fn for_stderr(&self, is_terminal: bool) -> String {
        match self {
            _ if !is_terminal => self.to_string(),
            Self::DataFolder { path, refusal } => refusal.sentence(path),
            Self::DataFolderNotMade { path, source } => {
                format!("could not create {}: {source}", path.display())
            }
            Self::AlreadyRunning(dir) => format!("another engine is already running with {}", dir.display()),
            other => other.to_string(),
        }
    }
}

impl std::error::Error for StartError {}

pub(crate) fn io_error(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> StartError {
    let path = path.to_owned();
    move |source| StartError::Io { action, path, source }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "/home/me/.local/share/bitwire";

    #[test]
    fn a_folder_not_made_or_held_names_its_path_only_on_a_terminal() {
        let held = || StartError::AlreadyRunning(PATH.into());
        let not_made = || StartError::DataFolderNotMade {
            path: PATH.into(),
            source: io::Error::from_raw_os_error(13),
        };
        let denied = io::Error::from_raw_os_error(13);

        for error in [held(), not_made()] {
            assert!(!error.for_stderr(false).contains(PATH), "{error:?}");
            assert!(!error.refused().line().contains(PATH), "{error:?}");
        }
        assert_eq!(
            held().for_stderr(true),
            format!("another engine is already running with {PATH}")
        );
        assert_eq!(
            not_made().for_stderr(true),
            format!("could not create {PATH}: {denied}")
        );
        assert_eq!(
            not_made().for_stderr(false),
            format!("could not create the data folder: {denied}")
        );
    }
}
