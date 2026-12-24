//! The job log as `job.get` returns it with `include: ["log"]`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::listing::encoded_len;
use crate::log::{JobLog, LogEvent, LogLevel, LoggedEntry};

/// The most bytes of entries a log view holds, as JSON: the newest that
/// fit; `hasEarlier` says any older were left out (ARCHITECTURE §9.2).
pub const MAX_LOG_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobLogView {
    /// Oldest first.
    pub entries: Vec<LogEntryView>,
    /// Older entries were dropped to keep the log within its bounds, or
    /// left out to keep this view within [`MAX_LOG_BYTES`].
    pub has_earlier: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LogEntryView {
    /// Grows with every entry; `logAfter` takes it to fetch only newer ones.
    pub seq: u64,
    /// Unix seconds.
    pub at: i64,
    pub level: LogLevel,
    #[serde(flatten)]
    pub event: LogEvent,
}

impl From<&LoggedEntry> for LogEntryView {
    fn from(logged: &LoggedEntry) -> Self {
        Self {
            seq: logged.seq,
            at: logged.entry.at.0,
            level: logged.entry.event.level(),
            event: logged.entry.event.clone(),
        }
    }
}

impl From<&JobLog> for JobLogView {
    /// The newest entries whose JSON fits [`MAX_LOG_BYTES`], oldest first.
    fn from(log: &JobLog) -> Self {
        let mut room = MAX_LOG_BYTES;
        let mut entries = Vec::new();
        for logged in log.entries.iter().rev() {
            let entry = LogEntryView::from(logged);
            let len = encoded_len(&entry) + 1;
            if len > room {
                break;
            }
            room -= len;
            entries.push(entry);
        }
        entries.reverse();
        Self {
            has_earlier: log.has_earlier || entries.len() < log.entries.len(),
            entries,
        }
    }
}
