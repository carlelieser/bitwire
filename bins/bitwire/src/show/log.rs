//! A job's log as lines: the time, the level, and what happened.

use bw_core::api::job::{JobView, LogEntryView};
use serde_json::Value;

use crate::clock::utc;

/// The last lines `show` prints unless the log is asked for in full.
const TAIL: usize = 20;

/// How much of the log `show` prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Tail,
    Full,
}

pub fn lines(job: &JobView, extent: Extent) -> Vec<String> {
    let Some(log) = &job.log else {
        return Vec::new();
    };
    let skipped = match extent {
        Extent::Full => 0,
        Extent::Tail => log.entries.len().saturating_sub(TAIL),
    };
    let mut lines: Vec<String> = Vec::new();
    if log.has_earlier || skipped > 0 {
        lines.push("(earlier entries are not shown)".to_owned());
    }
    lines.extend(log.entries.iter().skip(skipped).map(line));
    lines
}

fn line(entry: &LogEntryView) -> String {
    let event = serde_json::to_value(&entry.event).expect("a unit enum is plain JSON");
    let level = serde_json::to_value(entry.level).expect("a unit enum is plain JSON");
    let words = event["kind"].as_str().unwrap_or("event").replace('_', " ");
    let reason = match event.get("message").and_then(Value::as_str) {
        Some(message) => format!(": {message}"),
        None => String::new(),
    };
    format!(
        "{}  {}  {words}{reason}",
        utc(entry.at),
        level.as_str().unwrap_or("info")
    )
}
