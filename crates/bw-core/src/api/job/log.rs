//! The job log as `job.get` returns it with `include: ["log"]`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::log::{JobLog, LogEvent, LogLevel, LoggedEntry};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobLogView {
    /// Oldest first.
    pub entries: Vec<LogEntryView>,
    /// Older entries were dropped to keep the log within its bounds.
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
            // An entry stored before the bounds is cut as it is shown.
            event: logged.entry.event.clone().bounded(),
        }
    }
}

impl From<&JobLog> for JobLogView {
    fn from(log: &JobLog) -> Self {
        Self {
            entries: log.entries.iter().map(LogEntryView::from).collect(),
            has_earlier: log.has_earlier,
        }
    }
}
