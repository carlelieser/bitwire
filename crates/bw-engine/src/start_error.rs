//! Why an engine did not start, as `bitwired` writes it and exits with.
//! It goes two ways (A-123). Its `Display` is the log's copy: a path of
//! the engine's own is written as the logs write it, with the home folder
//! as `~` (FEATURES F-7.3). [`OwnLine::terminal`] is the line for the
//! person at their own terminal, with each path in full. Either way an
//! error beneath it is named by its kind, and `config.toml`'s content is
//! never quoted. The data folder's refusals, and a folder not made or
//! held, are named by the folder's role on a stderr that is no terminal
//! ([`StartError::for_stderr`], A-140).

use std::fmt;
use std::io;

use bw_core::exit::{self, Refusal};
use bw_core::own_path::{Form, OwnLine, OwnPath};
use bw_core::ports::{StateError, StateErrorKind};

use crate::data_folder::FolderRefusal;

pub enum StartError {
    /// Another engine holds the data folder's lock.
    AlreadyRunning(OwnPath),
    /// The data folder is another user's, or cannot be kept owner-only;
    /// `path` is the one asked for, shown only to a person.
    DataFolder {
        path: OwnPath,
        refusal: FolderRefusal,
    },
    /// The data folder could not be made, or its protection had; `path`
    /// is the one asked for, shown only to a person.
    DataFolderNotMade {
        path: OwnPath,
        source: io::Error,
    },
    Io {
        action: &'static str,
        path: OwnPath,
        source: io::Error,
    },
    State(StateError),
    /// A variable or a flag holds a value this engine refuses; the reason
    /// names which.
    Settings(String),
    /// `config.toml` is not TOML, or holds a value this engine refuses.
    ConfigFile(ConfigFileRefusal),
    /// The managed policy cannot be read or holds a value the engine
    /// refuses; the reason names where.
    Policy(String),
    /// An adapter or the application engine could not start.
    Setup(String),
}

/// Why `config.toml` is refused: the file, where in it, and why, in words
/// that quote none of it: the parser's message, or the key and the rule
/// its value breaks.
#[derive(Debug)]
pub struct ConfigFileRefusal {
    pub file: OwnPath,
    /// The line and column, from 1, where the parser stopped or the key is.
    pub at: Option<(usize, usize)>,
    pub message: String,
}

/// The log's copy: the sink writes this (A-123).
impl fmt::Display for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_line(formatter, Form::Logged)
    }
}

/// The log's copy, so a `{:?}` writes no store text and no home folder.
impl fmt::Debug for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "StartError({self})")
    }
}

impl OwnLine for StartError {
    fn write_line(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result {
        match self {
            Self::AlreadyRunning(dir) => {
                write!(
                    formatter,
                    "another engine is already running with {}",
                    dir.shown(form)
                )
            }
            Self::DataFolder { refusal, .. } => formatter.write_str(&refusal.role_text()),
            Self::DataFolderNotMade { path, source } => {
                write!(
                    formatter,
                    "could not create {}: {}",
                    path.shown(form),
                    source.kind()
                )
            }
            Self::Io { action, path, source } => {
                write!(
                    formatter,
                    "could not {action} {}: {}",
                    path.shown(form),
                    source.kind()
                )
            }
            Self::State(error) => write!(formatter, "could not open engine state ({})", error.kind.name()),
            Self::Settings(_) | Self::ConfigFile(_) => {
                formatter.write_str("invalid settings: ")?;
                self.write_reason(formatter, form)
            }
            Self::Policy(reason) => write!(formatter, "managed policy: {reason}"),
            Self::Setup(reason) => write!(formatter, "could not start the engine: {reason}"),
        }
    }
}

impl StartError {
    /// The reason alone, without the kind's words, for a refusal that has
    /// one. The data folder is named by its role: the marked line is
    /// written whether or not stderr is a terminal, and a client fills in
    /// the folder it asked for.
    fn write_reason(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result {
        match self {
            Self::Settings(reason) | Self::Policy(reason) => formatter.write_str(reason),
            Self::ConfigFile(refusal) => {
                write!(formatter, "{}: ", refusal.file.shown(form))?;
                if let Some((line, column)) = refusal.at {
                    write!(formatter, "line {line}, column {column}: ")?;
                }
                formatter.write_str(&refusal.message)
            }
            Self::DataFolder { refusal, .. } => formatter.write_str(&refusal.reason()),
            Self::AlreadyRunning(_) | Self::DataFolderNotMade { .. } => formatter.write_str(&self.by_role()),
            other => other.write_line(formatter, form),
        }
    }

    /// A folder not made or held, by the data folder's role: no path.
    fn by_role(&self) -> String {
        match self {
            Self::DataFolderNotMade { source, .. } => {
                format!("could not create the data folder: {}", source.kind())
            }
            Self::AlreadyRunning(_) => "another engine is already running with the data folder".to_owned(),
            other => other.to_string(),
        }
    }

    /// The exit status `bitwired` ends with for this refusal.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::AlreadyRunning(_) => exit::ALREADY_RUNNING,
            Self::Settings(_) | Self::ConfigFile(_) => exit::INVALID_SETTINGS,
            Self::Policy(_) => exit::INVALID_POLICY,
            Self::DataFolder { refusal, .. } => refusal.exit_code(),
            Self::State(error) if error.kind == StateErrorKind::NewerSchema => exit::NEWER_DATABASE,
            _ => 1,
        }
    }

    /// The refusal as `bitwired` writes it on stderr for a client to read:
    /// its kind, and the reason without the kind's words, each path in
    /// full but the data folder's. A client reads the kind, never a path
    /// out of the reason.
    pub fn refused(&self) -> exit::Refused {
        let kind = match self {
            Self::ConfigFile(_) => Some(Refusal::InvalidConfigFile),
            other => Refusal::of_status(i32::from(other.exit_code())),
        };
        exit::Refused {
            kind,
            reason: Reason(self).to_string(),
        }
    }

    /// The refusal as `bitwired` says it on stderr, after the marked line.
    /// The data folder is named only when stderr is a terminal, a person
    /// who started `bitwired` themselves (and who may keep that terminal
    /// as a log, their own choice); collected by a service manager it is a
    /// log, so the folder is named by its role (A-140). Every other line
    /// is the terminal's (A-123).
    pub fn for_stderr(&self, is_terminal: bool) -> String {
        match self {
            Self::DataFolder { path, refusal } if is_terminal => refusal.sentence(path.full()),
            Self::DataFolder { refusal, .. } => refusal.role_text(),
            Self::AlreadyRunning(_) | Self::DataFolderNotMade { .. } if !is_terminal => self.by_role(),
            other => other.terminal().to_string(),
        }
    }
}

/// A refusal's reason, with each path in full.
struct Reason<'a>(&'a StartError);

impl fmt::Display for Reason<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_reason(formatter, Form::Full)
    }
}

impl std::error::Error for StartError {}

pub(crate) fn io_error(action: &'static str, path: OwnPath) -> impl FnOnce(io::Error) -> StartError {
    move |source| StartError::Io { action, path, source }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::EngineConfig;

    const PATH: &str = "/home/me/.local/share/bitwire";

    #[test]
    fn a_folder_not_made_or_held_names_its_path_only_on_a_terminal() {
        let own = || EngineConfig::for_data_dir(PathBuf::from(PATH)).roots().data();
        let held = || StartError::AlreadyRunning(own());
        let not_made = || StartError::DataFolderNotMade {
            path: own(),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        };
        let denied = io::ErrorKind::PermissionDenied;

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
