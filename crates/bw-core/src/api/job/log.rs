use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::listing::encoded_len;
use crate::log::{JobLog, LogEvent, LogLevel, LoggedEntry};

pub const MAX_LOG_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobLogView {
    /// Oldest first.
    pub entries: Vec<LogEntryView>,
    /// Older entries were dropped to keep the log within its bounds, or
    /// left out to keep this view within [`MAX_LOG_BYTES`].
    pub has_earlier: bool,
    /// Entries after `logAfter` that were dropped before the first entry
    /// returned, when `logAfter` was given and the first entry's `seq` is
    /// not `logAfter + 1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_count: Option<u64>,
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

impl JobLogView {
    pub fn from_log(log: &JobLog, log_after: Option<u64>) -> Self {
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
        let skipped_count = match (log_after, entries.first()) {
            (Some(after), Some(first)) if first.seq > after + 1 => Some(first.seq - after - 1),
            _ => None,
        };
        Self {
            has_earlier: log.has_earlier || entries.len() < log.entries.len(),
            entries,
            skipped_count,
        }
    }
}
