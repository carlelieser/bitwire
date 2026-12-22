//! The job log (FEATURES F-5.1 "Detail pane", Log): what happened to a job,
//! stored with it and bounded (ARCHITECTURE §8.1). Kinds and field names
//! are stored and sent as they are, so they never change.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::job::{JobErrorKind, PauseReason};
use crate::locator::Locator;
use crate::time::Timestamp;

/// The most entries kept per job; an append past it drops the job's oldest.
pub const ENTRIES_PER_JOB: u64 = 500;

/// The most entries kept in all, whatever job they belong to; an append
/// past it drops the oldest.
pub const ENTRIES_KEPT: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Info,
    Warning,
    Error,
}

/// One thing that happened to a job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogEvent {
    Added,
    /// The job got a queue slot.
    Started,
    /// The probe was redirected; `to` is the final URL without user name,
    /// password, query, or fragment.
    Redirected {
        to: String,
    },
    /// The probe succeeded and bytes are on their way.
    #[serde(rename_all = "camelCase")]
    Downloading {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total_bytes: Option<u64>,
        has_ranges: bool,
    },
    /// One connection failed while others ran; its range is retried.
    ConnectionFailed {
        error: JobErrorKind,
        message: String,
    },
    /// The attempt failed and the next starts at `retryAt` (Unix seconds).
    #[serde(rename_all = "camelCase")]
    Retrying {
        error: JobErrorKind,
        message: String,
        retry_at: i64,
    },
    /// The network is down; the job waits for it.
    Offline,
    /// The host asked for no requests until `retryAt` (Unix seconds).
    #[serde(rename_all = "camelCase")]
    HostBusy {
        retry_at: i64,
    },
    Paused {
        reason: PauseReason,
    },
    Resumed,
    /// Hashing the file against its checksums.
    Verifying,
    /// The file matched these algorithms' checksums.
    Verified {
        algorithms: Vec<String>,
    },
    /// The file did not match its `algorithm` checksum; the download starts over.
    ChecksumMismatch {
        algorithm: String,
    },
    Completed,
    Failed {
        error: JobErrorKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// `job.retry` queued the failed job again.
    Retried,
    /// `job.refreshSource` gave the failed job a new link.
    LinkUpdated,
}

impl LogEvent {
    pub fn level(&self) -> LogLevel {
        match self {
            Self::Failed { .. } => LogLevel::Error,
            Self::ConnectionFailed { .. }
            | Self::Retrying { .. }
            | Self::Offline
            | Self::HostBusy { .. }
            | Self::ChecksumMismatch { .. } => LogLevel::Warning,
            Self::Paused { reason } => match reason {
                PauseReason::User | PauseReason::All | PauseReason::Queue => LogLevel::Info,
                _ => LogLevel::Warning,
            },
            _ => LogLevel::Info,
        }
    }
}

/// An entry as the engine appends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub at: Timestamp,
    pub event: LogEvent,
}

/// An entry as stored: `seq` orders every job's entries and only grows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggedEntry {
    pub seq: u64,
    pub entry: LogEntry,
}

/// A job's stored entries, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobLog {
    pub entries: Vec<LoggedEntry>,
    /// Older entries were dropped: the oldest kept is not `added`, or the
    /// bounds left none.
    pub has_earlier: bool,
}

/// A URL as the log keeps it: without user name, password, query, or
/// fragment, where credentials and signatures travel.
pub fn shown(locator: &Locator) -> String {
    let Locator::Url(url) = locator else {
        return locator.to_string();
    };
    let mut url = url.clone();
    // Only URLs that cannot have credentials refuse these, and they have none.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}
