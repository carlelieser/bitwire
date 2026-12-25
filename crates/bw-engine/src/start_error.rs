//! Why an engine did not start, as `bitwired` writes it and exits with.
//! It goes two ways (A-123). Its `Display` is the log's copy: a path of
//! the engine's own is written as the logs write it, with the home folder
//! as `~` (FEATURES F-7.3). [`OwnLine::terminal`] is the line for the
//! person at their own terminal, with each path in full. Either way an
//! error beneath it is named by its kind, and `config.toml`'s content is
//! never quoted. On a stderr that is no terminal, which whatever reads it
//! may keep as a log, no path is named at all: each own path is named by
//! its folder's role ([`StartError::for_stderr`], A-140), and so is every
//! path in the marked line's reason, which a client fills in.

use std::fmt;
use std::io;

use bw_core::exit::{self, Part, Refusal};
use bw_core::own_path::{Form, OwnLine, OwnPath};
use bw_core::ports::{StateError, StateErrorKind};

use crate::data_folder::FolderRefusal;

/// Why others' changes refuse the settings file, as the marked line and
/// the log give it: no path.
const OTHERS_CHANGE: &str = "other people on this computer can change it";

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
    /// Boxed, so the error stays small to return.
    ConfigFile(Box<ConfigFileRefusal>),
    /// Others could change `config.toml`, or Bitwire's own folder for it:
    /// starting without what it sets could send traffic another way
    /// (A-167). `file` is shown only to a person.
    ConfigOpen {
        file: OwnPath,
        part: Part,
    },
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
            Self::ConfigOpen { part, .. } => write_config_refused(formatter, *part),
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

/// The refusal of the settings file, or of its folder, that others can change.
fn write_config_refused(formatter: &mut fmt::Formatter<'_>, part: Part) -> fmt::Result {
    let what = match part {
        Part::File => "the settings file",
        Part::Folder => "the settings file's folder",
    };
    write!(
        formatter,
        "{what} is refused (others_can_change): {OTHERS_CHANGE}"
    )
}

impl StartError {
    /// The reason alone, without the kind's words, for a refusal that has
    /// one.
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
            Self::ConfigOpen { .. } => formatter.write_str(OTHERS_CHANGE),
            other => other.write_line(formatter, form),
        }
    }

    /// The exit status `bitwired` ends with for this refusal.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::AlreadyRunning(_) => exit::ALREADY_RUNNING,
            Self::Settings(_) | Self::ConfigFile(_) => exit::INVALID_SETTINGS,
            Self::Policy(_) => exit::INVALID_POLICY,
            Self::DataFolder { refusal, .. } => refusal.exit_code(),
            Self::ConfigOpen { .. } => exit::OTHERS_CAN_CHANGE,
            Self::State(error) if error.kind == StateErrorKind::NewerSchema => exit::NEWER_DATABASE,
            _ => 1,
        }
    }

    /// The refusal as `bitwired` writes it on stderr for a client to read:
    /// its kind, and the reason without the kind's words, each own path by
    /// its folder's role, as the line is written whether or not stderr is
    /// a terminal. A client reads the kind, never a path out of the reason,
    /// and names the folders it asked for in the roles' place
    /// (`own_path::in_full`).
    pub fn refused(&self) -> exit::Refused {
        let kind = match self {
            Self::DataFolder { refusal, .. } => return refusal.marked(),
            Self::ConfigFile(_) => Some(Refusal::InvalidConfigFile),
            Self::ConfigOpen { part, .. } => return exit::Refused::config(*part, OTHERS_CHANGE),
            other => Refusal::of_status(i32::from(other.exit_code())),
        };
        exit::Refused::new(kind, Reason(self).to_string())
    }

    /// The refusal as `bitwired` says it on stderr, after the marked line.
    /// A path is named only when stderr is a terminal, a person who
    /// started `bitwired` themselves (and who may keep that terminal as a
    /// log, their own choice): the data folder's refusal in Product's
    /// sentence, every other line with its paths in full (A-123).
    /// Collected by a service manager or a client it is a log, so each own
    /// path is named by its folder's role (A-140).
    pub fn for_stderr(&self, is_terminal: bool) -> String {
        match self {
            Self::DataFolder { path, refusal } if is_terminal => refusal.sentence(path.full()),
            Self::ConfigOpen { file, .. } if is_terminal => {
                let sentence = self.refused().sentence(file.full(), file.full());
                sentence.expect("a settings file refusal has its sentence")
            }
            other => other.on_stderr(is_terminal).to_string(),
        }
    }
}

/// A refusal's reason, each own path by its folder's role.
struct Reason<'a>(&'a StartError);

impl fmt::Display for Reason<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_reason(formatter, Form::Unnamed)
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

    #[test]
    fn a_file_refused_or_not_opened_is_named_by_its_folder_off_a_terminal() {
        let roots = || EngineConfig::for_data_dir(PathBuf::from(PATH)).roots();
        let denied = io::ErrorKind::PermissionDenied;
        let not_opened = StartError::Io {
            action: "open",
            path: roots().data().join(bw_core::paths::DATABASE),
            source: io::Error::from(denied),
        };
        let refused_file = StartError::ConfigFile(Box::new(ConfigFileRefusal {
            file: roots().config().join(bw_core::paths::CONFIG_FILE),
            at: Some((2, 5)),
            message: "expected a value".to_owned(),
        }));
        let database = std::path::Path::new(PATH).join(bw_core::paths::DATABASE);

        assert_eq!(
            not_opened.for_stderr(false),
            format!("could not open bitwire.db in the data folder: {denied}")
        );
        assert_eq!(
            not_opened.for_stderr(true),
            format!("could not open {}: {denied}", database.display())
        );
        assert_eq!(
            refused_file.for_stderr(false),
            "invalid settings: config.toml in the data folder: line 2, column 5: expected a value"
        );
        for error in [not_opened, refused_file] {
            assert!(!error.refused().line().contains(PATH), "{error:?}");
        }
    }
}
