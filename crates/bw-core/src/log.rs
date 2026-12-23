//! The job log (FEATURES F-5.1 "Detail pane", Log): what happened to a job,
//! stored with it and bounded (ARCHITECTURE §8.1). Kinds and field names
//! are stored and sent as they are, so they never change.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::job::{JobErrorKind, PauseReason};
use crate::ports::{FailureDetail, StorageFault};
use crate::text_bounds::{JobText, cut_owned};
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
    /// The probe was redirected; `to` is where the redirects ended, its
    /// scheme, host, and port alone.
    Redirected {
        to: String,
        /// `to` was cut to its bound as it was stored.
        #[serde(default, rename = "isTruncated", skip_serializing_if = "is_false")]
        is_truncated: bool,
    },
    /// The probe succeeded and bytes are on their way.
    #[serde(rename_all = "camelCase")]
    Downloading {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total_bytes: Option<u64>,
        has_ranges: bool,
    },
    /// A connection failed while others ran, and its range is retried;
    /// `count` failures of this `error` in a row, the first at `firstAt`
    /// (Unix seconds), the last at the entry's time, with its `message`.
    #[serde(rename_all = "camelCase")]
    ConnectionFailed {
        error: JobErrorKind,
        message: String,
        count: u32,
        first_at: i64,
        /// `message` was cut to its bound as it was stored.
        #[serde(default, skip_serializing_if = "is_false")]
        is_truncated: bool,
    },
    /// The attempt failed and the next starts at `retryAt` (Unix seconds).
    #[serde(rename_all = "camelCase")]
    Retrying {
        error: JobErrorKind,
        message: String,
        retry_at: i64,
        #[serde(default, skip_serializing_if = "is_false")]
        is_truncated: bool,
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
    /// `message` is the reason alone; a failure on disk adds `storage`, and
    /// one a client words itself adds `detail`.
    Failed {
        error: JobErrorKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        storage: Option<StorageFault>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<FailureDetail>,
        #[serde(default, rename = "isTruncated", skip_serializing_if = "is_false")]
        is_truncated: bool,
    },
    /// The engine quit while the job ran; it queues again at the next start.
    Stopped,
    /// The engine stopped without stopping the job, as in a crash; the
    /// job was queued again as the engine started.
    Interrupted,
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
            | Self::ChecksumMismatch { .. }
            | Self::Interrupted => LogLevel::Warning,
            Self::Paused { reason } => match reason {
                PauseReason::User | PauseReason::All | PauseReason::Queue => LogLevel::Info,
                _ => LogLevel::Warning,
            },
            _ => LogLevel::Info,
        }
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

impl LogEvent {
    /// The event with its text within its bound, the cut recorded: how the
    /// engine stores it, so no entry is past its bound.
    #[must_use]
    pub fn bounded(mut self) -> Self {
        let (text, value, flag) = match &mut self {
            Self::Redirected { to, is_truncated } => (JobText::Origin, to, is_truncated),
            Self::ConnectionFailed {
                message,
                is_truncated,
                ..
            }
            | Self::Retrying {
                message,
                is_truncated,
                ..
            }
            | Self::Failed {
                message: Some(message),
                is_truncated,
                ..
            } => (JobText::ErrorMessage, message, is_truncated),
            _ => return self,
        };
        let (kept, is_cut) = cut_owned(text, std::mem::take(value));
        *value = kept;
        *flag |= is_cut;
        self
    }
}

/// An entry as the engine appends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub at: Timestamp,
    pub event: LogEvent,
}

impl LogEntry {
    /// One connection's failure at `at`.
    pub fn connection_failed(at: Timestamp, error: JobErrorKind, message: String) -> Self {
        let event = LogEvent::ConnectionFailed {
            error,
            message,
            count: 1,
            first_at: at.0,
            is_truncated: false,
        };
        Self { at, event }
    }

    /// Whether an entry before this one may take it in ([`LogEntry::merged`]).
    pub fn can_merge(&self) -> bool {
        matches!(self.event, LogEvent::ConnectionFailed { .. })
    }

    /// This entry with `next` taken in, when `next` repeats it: connection
    /// failures of one kind in a row become one entry, so a flaky link
    /// cannot crowd the log.
    pub fn merged(&self, next: &Self) -> Option<Self> {
        let LogEvent::ConnectionFailed {
            error,
            count,
            first_at,
            ..
        } = &self.event
        else {
            return None;
        };
        let LogEvent::ConnectionFailed {
            error: next_error,
            message,
            count: more,
            is_truncated,
            ..
        } = &next.event
        else {
            return None;
        };
        let event = LogEvent::ConnectionFailed {
            error: *next_error,
            message: message.clone(),
            count: count.saturating_add(*more),
            first_at: *first_at,
            is_truncated: *is_truncated,
        };
        (error == next_error).then_some(Self { at: next.at, event })
    }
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

/// A URL as the log keeps it: its scheme, host, and port alone, since
/// credentials, tokens, and signatures travel in the rest.
pub fn origin(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    }
}
