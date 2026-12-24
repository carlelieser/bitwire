//! What plugins write to their log (PLUGINS §3.2): redacted, cut to
//! size, bounded per call, and kept in a ring per plugin.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use bw_core::plugin::PluginId;
use bw_core::text::shown;
use bw_core::time::Timestamp;
use url::Url;

/// The longest message kept, in bytes; a longer one is cut at a character
/// and ends in `…`.
pub const MAX_LINE_BYTES: usize = 2048;
const ELLIPSIS: char = '…';
/// Lines one call may write; past it, one line says how many were dropped.
pub const LINES_PER_CALL: usize = 100;
/// Lines kept per plugin, oldest dropped first.
pub const LINES_KEPT: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub at: Timestamp,
    pub level: Level,
    /// The extension the call was made to, or `lifecycle`.
    pub source: String,
    pub message: String,
}

/// Every plugin's log ring.
#[derive(Debug, Default)]
pub struct PluginLogs {
    rings: Mutex<BTreeMap<PluginId, VecDeque<LogLine>>>,
}

impl PluginLogs {
    /// The plugin's kept lines, oldest first.
    pub fn lines(&self, plugin: &PluginId) -> Vec<LogLine> {
        let rings = self.rings.lock().expect("plugin logs lock");
        rings
            .get(plugin)
            .map(|ring| ring.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Forgets a plugin's log, as uninstalling it does.
    pub fn clear(&self, plugin: &PluginId) {
        self.rings.lock().expect("plugin logs lock").remove(plugin);
    }

    fn push(&self, plugin: &PluginId, line: LogLine) {
        let mut rings = self.rings.lock().expect("plugin logs lock");
        let ring = rings.entry(plugin.clone()).or_default();
        if ring.len() == LINES_KEPT {
            ring.pop_front();
        }
        ring.push_back(line);
    }
}

/// One call's writer into the plugin's ring: it counts the lines the
/// call wrote.
#[derive(Debug)]
pub struct CallLog {
    logs: Arc<PluginLogs>,
    plugin: PluginId,
    source: String,
    written: usize,
}

impl CallLog {
    pub fn new(logs: Arc<PluginLogs>, plugin: PluginId, source: impl Into<String>) -> Self {
        Self {
            logs,
            plugin,
            source: source.into(),
            written: 0,
        }
    }

    /// Keeps `message` redacted and cut to size, unless the call wrote its
    /// share; the first line past it says so.
    pub fn write(&mut self, at: Timestamp, level: Level, message: &str) {
        self.written = self.written.saturating_add(1);
        let message = match self.written {
            count if count <= LINES_PER_CALL => redacted(message),
            count if count == LINES_PER_CALL + 1 => {
                format!("further lines of this call dropped after {LINES_PER_CALL}")
            }
            _ => return,
        };
        let line = LogLine {
            at,
            level,
            source: self.source.clone(),
            message,
        };
        self.logs.push(&self.plugin, line);
    }
}

/// `message` with each URL cut to its origin, as the job log keeps URLs
/// (ARCHITECTURE §8.1), shown by the one rule for plugin text (so a line
/// break or a bidirectional override cannot forge or reorder a line), and
/// its length capped. Best effort: a secret written without a URL stays.
pub fn redacted(message: &str) -> String {
    let words: Vec<String> = message.split(' ').map(redacted_word).collect();
    let line = shown(&words.join(" "));
    cut_marked(&line, MAX_LINE_BYTES)
}

/// `text` within `limit` bytes; a cut one ends in `…`, which fits within
/// the limit too, as all cut text ends.
fn cut_marked(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut kept = cut(text, limit.saturating_sub(ELLIPSIS.len_utf8())).to_owned();
    kept.push(ELLIPSIS);
    kept
}

fn redacted_word(word: &str) -> String {
    if !word.contains("://") {
        return word.to_owned();
    }
    let trimmed = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | ')' | '<' | '>' | ',' | ';'));
    let Ok(url) = Url::parse(trimmed) else {
        return "<url>".to_owned();
    };
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    }
}

/// The longest prefix of `text` within `limit` bytes that ends on a
/// character boundary.
pub fn cut(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let end = (0..=limit)
        .rev()
        .find(|&index| text.is_char_boundary(index))
        .unwrap_or(0);
    &text[..end]
}
