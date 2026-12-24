//! Why an engine did not start, as `bitwired` writes it and exits with.
//! It goes two ways (A-123). Its `Display` is the log's copy: a path of
//! the engine's own is written as the logs write it, with the home folder
//! as `~` (FEATURES F-7.3). [`OwnLine::terminal`] is the line for the
//! person at their own terminal, with each path in full. Either way an
//! error beneath it is named by its kind, and `config.toml`'s content is
//! never quoted.

use std::fmt;
use std::io;

use bw_core::exit::{self, Refusal};
use bw_core::own_path::{Form, OwnLine, OwnPath};
use bw_core::ports::{StateError, StateErrorKind};

pub enum StartError {
    /// Another engine holds the data folder's lock.
    AlreadyRunning(OwnPath),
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
    /// The reason alone, without the kind's words, for a refusal that has one.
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
            other => other.write_line(formatter, form),
        }
    }

    /// The exit status `bitwired` ends with for this refusal.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::AlreadyRunning(_) => exit::ALREADY_RUNNING,
            Self::Settings(_) | Self::ConfigFile(_) => exit::INVALID_SETTINGS,
            Self::Policy(_) => exit::INVALID_POLICY,
            Self::State(error) if error.kind == StateErrorKind::NewerSchema => exit::NEWER_DATABASE,
            _ => 1,
        }
    }

    /// The refusal as `bitwired` writes it on stderr for a client to read:
    /// its kind, and the reason without the kind's words, each path in
    /// full. A client reads the kind, never a path out of the reason.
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
