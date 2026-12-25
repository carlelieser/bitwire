use std::fmt;

use bw_core::add_key::KeyRefusal;
use bw_core::api::job::JobState;
use bw_core::api::settings::{PairRefusal, SettingLayer};
use bw_core::api::{ConnectionLimit, ErrorField};
use bw_core::category::CategoryRefusal;
use bw_core::ids::{JobId, QueueId, RemovalId};
use bw_core::job::State;
use bw_core::limit_rules::LimitRefusal;
use bw_core::locator::LocatorRule;
use bw_core::path::PathError;
use bw_core::ports::{AdapterFailure, PluginRefusal, StateError, StorageError};
use bw_core::proxy::ProxyField;
use bw_core::request_rules::RequestRefusal;
use bw_core::retention::RetentionRule;
use bw_core::setting_rules::SettingRefusal;
use bw_core::text_bounds::TooLong;
use bw_core::time::Timestamp;

use crate::torrent::TorrentRefusal;

mod folder;
mod kind;
mod unsupported;

pub use folder::FolderRefusal;

/// Why a use case was refused or could not run. `Display` is the reason
/// alone, for people: the kind travels as the variant, and on the wire as
/// the error's code and data (ARCHITECTURE §9.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppError {
    UnknownJob(JobId),
    UnknownQueue(QueueId),
    /// No removal to undo by this id, or its undo window has closed.
    UnknownRemoval(RemovalId),
    /// The command does not apply to the job in its current state.
    NotAllowed {
        job: JobId,
        state: State,
        command: &'static str,
    },
    /// The input or folder cannot be downloaded, with the reason.
    InvalidInput(String),
    /// A folder that is not a full path, is missing, is a file, or cannot
    /// be written to, with the rule it breaks.
    Folder(FolderRefusal),
    /// A request option the job could not send.
    RequestOption(RequestRefusal),
    /// A link or folder longer than a job's may be.
    TooLong(TooLong),
    /// The folder `field` names is not valid Unicode (#598).
    FolderNotUnicode(ErrorField),
    /// A new job's file path, its folder and name together, is longer than
    /// a job's folder may be; `row` is the job's place in an add of several.
    PathTooLong {
        refusal: TooLong,
        row: Option<usize>,
    },
    /// A category that is not one, or a list of them a setting refuses.
    Category(CategoryRefusal),
    /// `config.toml` holds a value its key refuses, alone or beside
    /// another layer's; the engine does not start under it.
    InvalidConfigFile(ConfigRefusal),
    /// The managed policy holds a value its key refuses; the engine does
    /// not start under it.
    InvalidPolicy(String),
    /// A setting a layer above the stored ones fixes: a variable, a flag,
    /// or the managed policy.
    Locked {
        key: String,
        layer: SettingLayer,
        /// The variable, flag, or policy that holds the value.
        origin: String,
    },
    /// A speed limit that is not one.
    Limit(LimitRefusal),
    /// A `history.retention` that is not one.
    Retention(RetentionRule),
    /// A setting's value outside what the setting allows.
    Setting(SettingRefusal),
    /// A proxy setting refused, with the key it is about.
    Proxy {
        field: ProxyField,
        reason: String,
    },
    /// A write that leaves two settings checked together disagreeing, with
    /// the other one and where its value comes from.
    Pair {
        reason: String,
        refusal: Box<PairRefusal>,
    },
    /// A file of this name is already in the folder.
    NameTaken(String),
    /// Every numbered name of this one, up to `(9999)`, is taken.
    NamesExhausted(String),
    /// The job's folder is inside the folder of torrent job `torrent`, where
    /// every name may be that job's; `row` is its place in an add of
    /// several, and `is_by_category` whether category sorting chose it.
    FolderClaimed {
        torrent: JobId,
        row: Option<usize>,
        is_by_category: bool,
    },
    /// This job already has the input.
    Duplicate(JobId),
    /// A torrent that cannot be added, with why.
    Torrent(TorrentRefusal),
    /// The key of the add's row at `row`, which an earlier row gave or a
    /// job holds for another row.
    AddKey {
        row: usize,
        refusal: KeyRefusal,
    },
    /// No protocol adapter handles the input; `row` is its place in an add
    /// of several.
    Unsupported {
        input: String,
        row: Option<usize>,
        /// The rule the link broke when a protocol would take its form.
        rule: Option<LocatorRule>,
    },
    /// A probe reached the source and failed.
    Adapter(AdapterFailure),
    Storage(StorageError),
    State(StateError),
    /// A `plugin.*` call the plugin port refused.
    Plugin(PluginRefusal),
    /// The engine is stopping, so the work did not begin.
    Stopping,
    /// `job.probe` sent nothing: every connection this limit allows stayed
    /// in use for as long as it waits.
    ConnectionsInUse(ConnectionLimit),
    /// `job.probe` sent nothing: the host is quiet after a `Retry-After`
    /// until this time.
    HostBusy(Timestamp),
    /// The request context could not be sealed: the credential store is
    /// unavailable, or the key is missing; the failure's detail says which.
    Credentials(AdapterFailure),
}

impl From<LimitRefusal> for AppError {
    fn from(refusal: LimitRefusal) -> Self {
        Self::Limit(refusal)
    }
}

/// The reason alone, so a failure's message names no folder.
impl From<PathError> for AppError {
    fn from(error: PathError) -> Self {
        Self::InvalidInput(format!("the file's path {}", error.reason()))
    }
}

impl From<PluginRefusal> for AppError {
    fn from(refusal: PluginRefusal) -> Self {
        Self::Plugin(refusal)
    }
}

impl From<StateError> for AppError {
    fn from(error: StateError) -> Self {
        Self::State(error)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownJob(job) => write!(formatter, "no job {job}"),
            Self::UnknownQueue(queue) => write!(formatter, "no queue {queue}"),
            Self::UnknownRemoval(_) => formatter.write_str("that removal is final now"),
            Self::NotAllowed { job, state, command } => not_allowed(formatter, *job, *state, command),
            Self::InvalidInput(reason)
            | Self::InvalidPolicy(reason)
            | Self::Proxy { reason, .. }
            | Self::Pair { reason, .. } => formatter.write_str(reason),
            Self::InvalidConfigFile(refusal) => write!(formatter, "{refusal}"),
            Self::RequestOption(refusal) => write!(formatter, "{refusal}"),
            Self::AddKey { refusal, .. } => write!(formatter, "{refusal}"),
            Self::TooLong(refusal) | Self::PathTooLong { refusal, .. } => {
                write!(formatter, "{refusal}")
            }
            Self::Category(refusal) => write!(formatter, "{refusal}"),
            Self::Locked { key, origin, .. } => locked(formatter, key, origin),
            Self::Limit(refusal) => write!(formatter, "{refusal}"),
            Self::Retention(rule) => write!(formatter, "history.retention {rule}"),
            Self::Setting(refusal) => write_setting(formatter, refusal),
            Self::NameTaken(_)
            | Self::NamesExhausted(_)
            | Self::FolderClaimed { .. }
            | Self::FolderNotUnicode(_)
            | Self::Folder(_) => self.name_reason(formatter),
            Self::Duplicate(job) => write!(formatter, "job {job} already downloads this"),
            Self::Torrent(refusal) => write!(formatter, "{refusal}"),
            Self::Unsupported { input, rule, .. } => unsupported::write(formatter, input, *rule),
            Self::Adapter(failure) => write!(formatter, "{failure}"),
            Self::Storage(error) => write!(formatter, "{error}"),
            Self::State(error) => write!(formatter, "{error}"),
            Self::Plugin(refusal) => write!(formatter, "{refusal}"),
            Self::Credentials(error) => write!(formatter, "{error}"),
            Self::Stopping => formatter.write_str("the engine is stopping"),
            Self::ConnectionsInUse(limit) => formatter.write_str(in_use(*limit)),
            Self::HostBusy(_) => formatter.write_str("the host asked to wait"),
        }
    }
}

impl AppError {
    /// Why a name, or a folder, is not free, or a folder not readable as text.
    fn name_reason(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameTaken(name) => {
                write!(formatter, "a file named {name} already exists in this folder")
            }
            Self::NamesExhausted(name) => {
                write!(
                    formatter,
                    "every numbered name of {name} up to (9999) is taken in this folder"
                )
            }
            Self::FolderClaimed { torrent, .. } => {
                write!(
                    formatter,
                    "this folder is inside the folder of torrent job {torrent}"
                )
            }
            Self::Folder(refusal) => write!(formatter, "{refusal}"),
            Self::FolderNotUnicode(ErrorField::StorageDefaultDir) => {
                formatter.write_str("storage.default_dir is a folder whose name is not valid Unicode")
            }
            Self::FolderNotUnicode(_) => formatter.write_str("the folder's name is not valid Unicode"),
            _ => Ok(()),
        }
    }
}

/// A command that does not apply to `job` in `state`.
fn not_allowed(formatter: &mut fmt::Formatter<'_>, job: JobId, state: State, command: &str) -> fmt::Result {
    write!(
        formatter,
        "{command} does not apply to job {job} while it is {}",
        JobState::from(state).name()
    )
}

/// A setting refused, by its key and what it allows.
fn write_setting(formatter: &mut fmt::Formatter<'_>, refusal: &SettingRefusal) -> fmt::Result {
    let reason = crate::settings::allowed_reason(&refusal.allowed);
    write!(formatter, "{} {reason}", refusal.key)
}

/// A setting a variable, a flag, or the policy fixes.
fn locked(formatter: &mut fmt::Formatter<'_>, key: &str, origin: &str) -> fmt::Result {
    write!(formatter, "{key} is set by {origin}, which takes precedence")
}

/// Why a probe found no connection free under `limit`.
fn in_use(limit: ConnectionLimit) -> &'static str {
    match limit {
        ConnectionLimit::Host => "every connection the host's limit allows stayed in use",
        ConnectionLimit::Global => "every connection the global limit allows stayed in use",
    }
}

impl std::error::Error for AppError {}

impl AppError {
    /// The refusal of the add at `row`, which names the row when it is an
    /// input no protocol takes, a file path too long, or a folder inside a
    /// torrent's.
    pub(crate) fn at_row(self, row: usize) -> Self {
        match self {
            Self::Unsupported { input, rule, .. } => Self::Unsupported {
                input,
                row: Some(row),
                rule,
            },
            Self::PathTooLong { refusal, .. } => Self::PathTooLong {
                refusal,
                row: Some(row),
            },
            Self::FolderClaimed {
                torrent,
                is_by_category,
                ..
            } => Self::FolderClaimed {
                torrent,
                row: Some(row),
                is_by_category,
            },
            other => other,
        }
    }
}

/// Why `config.toml` is refused: where in the file, when that is known,
/// and the key and the rule it breaks. It names no path, which the engine
/// writes as its line's destination does, and quotes no value, which is
/// the person's (A-123).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigRefusal {
    /// The line and column, from 1, where the key is written.
    pub at: Option<(usize, usize)>,
    pub message: String,
}

impl fmt::Display for ConfigRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("config.toml: ")?;
        if let Some((line, column)) = self.at {
            write!(formatter, "line {line}, column {column}: ")?;
        }
        formatter.write_str(&self.message)
    }
}
