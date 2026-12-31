//! Its `Display` is the log's copy, with the home folder as `~`;
//! [`OwnLine::terminal`] is the person's, with each path in full. On a
//! stderr that is no terminal, which may be kept as a log, each own path is
//! named by its folder's role instead. `config.toml`'s content is never
//! quoted.

use std::fmt;
use std::io;

use bw_core::exit::{self, Part, Refusal};
use bw_core::own_path::{Form, OwnLine, OwnPath};
use bw_core::ports::{StateError, StateErrorKind};

use crate::data_folder::FolderRefusal;

const OTHERS_CHANGE: &str = "other people on this computer can change it";

pub enum StartError {
    AlreadyRunning(OwnPath),
    /// `path` is the one asked for, shown only to a person.
    DataFolder {
        path: OwnPath,
        refusal: FolderRefusal,
    },
    /// `path` is the one asked for, shown only to a person.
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
    Settings(String),
    /// Boxed, so the error stays small to return.
    ConfigFile(Box<ConfigFileRefusal>),
    /// Starting without what it sets could send traffic another way. `file` is
    /// shown only to a person.
    ConfigOpen {
        file: OwnPath,
        part: Part,
    },
    Policy(String),
    Setup(String),
}

/// In words that quote none of the file.
#[derive(Debug)]
pub struct ConfigFileRefusal {
    pub file: OwnPath,
    /// The line and column, from 1, where the parser stopped or the key is.
    pub at: Option<(usize, usize)>,
    pub message: String,
}

/// The log's copy.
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

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::AlreadyRunning(_) => exit::ALREADY_RUNNING,
            Self::Settings(_) | Self::ConfigFile(_) => exit::INVALID_SETTINGS,
            Self::Policy(_) => exit::INVALID_POLICY,
            Self::DataFolder { refusal, .. } => refusal.exit_code(),
            Self::ConfigOpen { .. } => exit::OTHERS_CAN_CHANGE,
            Self::State(error) if error.kind == StateErrorKind::NewerSchema => exit::NEWER_DATABASE,
            Self::State(error) if error.kind == StateErrorKind::MigrationFailed => exit::MIGRATION_FAILED,
            _ => 1,
        }
    }

    /// Each own path is named by its folder's role: a client reads the kind,
    /// never a path, and names the folders it asked for in their place.
    pub fn refused(&self) -> exit::Refused {
        let kind = match self {
            Self::DataFolder { refusal, .. } => return refusal.marked(),
            Self::ConfigFile(_) => Some(Refusal::InvalidConfigFile),
            Self::ConfigOpen { part, .. } => return exit::Refused::config(*part, OTHERS_CHANGE),
            other => Refusal::of_status(i32::from(other.exit_code())),
        };
        exit::Refused::new(kind, Reason(self).to_string())
    }

    /// A path is named only when stderr is a terminal. Collected by a service
    /// manager or a client, stderr is a log, so each own path is named by its
    /// folder's role.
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
