//! Kinds and field names are stored and sent as they are, so they never change.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

pub use crate::logged::{LoggedMessage, LoggedOrigin};

use crate::job::{JobErrorKind, PauseReason};
use crate::ports::{FailureDetail, StorageFault};
use crate::time::Timestamp;

pub const ENTRIES_PER_JOB: u64 = 500;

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
        #[serde(flatten)]
        to: LoggedOrigin,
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
        #[serde(flatten)]
        message: LoggedMessage,
        count: u32,
        first_at: i64,
    },
    /// The attempt failed and the next starts at `retryAt` (Unix seconds).
    #[serde(rename_all = "camelCase")]
    Retrying {
        error: JobErrorKind,
        #[serde(flatten)]
        message: LoggedMessage,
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
    /// `message` is the reason alone; a failure on disk adds `storage`, and
    /// one a client words itself adds `detail`.
    Failed {
        error: JobErrorKind,
        #[serde(flatten)]
        message: Option<LoggedMessage>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        storage: Option<StorageFault>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<FailureDetail>,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub at: Timestamp,
    pub event: LogEvent,
}

impl LogEntry {
    pub fn connection_failed(at: Timestamp, error: JobErrorKind, message: String) -> Self {
        let event = LogEvent::ConnectionFailed {
            error,
            message: LoggedMessage::cut(message),
            count: 1,
            first_at: at.0,
        };
        Self { at, event }
    }

    pub fn can_merge(&self) -> bool {
        matches!(self.event, LogEvent::ConnectionFailed { .. })
    }

    /// So a flaky link cannot crowd the log.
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
        };
        (error == next_error).then_some(Self { at: next.at, event })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggedEntry {
    pub seq: u64,
    pub entry: LogEntry,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobLog {
    pub entries: Vec<LoggedEntry>,
    pub has_earlier: bool,
}

/// Credentials, tokens, and signatures travel in the rest of the URL.
pub fn origin(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    }
}
