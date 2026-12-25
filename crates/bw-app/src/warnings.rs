//! The engine's warnings: one line each, sent as they happen to the
//! process that runs the engine, for its log, and the latest kept in
//! memory for `engine.diagnostics`.

use std::collections::VecDeque;
use std::sync::Mutex;

use bw_core::api::diagnostics::MAX_WARNING_BYTES;
use bw_core::bounded::Bounded;
use bw_core::warning::Warning;
use tokio::sync::broadcast;

/// Warnings kept for a log writer that falls behind.
const WARNINGS_KEPT: usize = 16;
/// The latest warnings `engine.diagnostics` shows.
const RECENT_KEPT: usize = 100;

pub(crate) struct Warnings {
    sender: broadcast::Sender<String>,
    /// The receiver made with `sender`, for the first [`Warnings::receiver`].
    first: Mutex<Option<broadcast::Receiver<String>>>,
    recent: Mutex<Recent>,
}

/// The latest warnings, typed, and how many older ones were let go.
#[derive(Default)]
struct Recent {
    kept: VecDeque<Warning>,
    dropped: u64,
}

impl Warnings {
    pub fn new() -> Self {
        let (sender, first) = broadcast::channel(WARNINGS_KEPT);
        Self {
            sender,
            first: Mutex::new(Some(first)),
            recent: Mutex::default(),
        }
    }

    /// Writes `warning` to the engine's log; with no writer listening, it
    /// is lost, which is no reason to fail the work that warns.
    pub fn send(&self, warning: impl Into<Warning>) {
        let warning = warning.into();
        let _ = self.sender.send(warning.logged());
        self.keep(warning.within(MAX_WARNING_BYTES));
    }

    /// The first call holds every line since the engine was created, up to
    /// the last `WARNINGS_KEPT`; a later call holds the lines from then on.
    pub fn receiver(&self) -> broadcast::Receiver<String> {
        let first = self.first.lock().expect("first warnings lock").take();
        first.unwrap_or_else(|| self.sender.subscribe())
    }

    pub fn sender(&self) -> broadcast::Sender<String> {
        self.sender.clone()
    }

    /// The latest warnings, oldest first, as a diagnostics report writes
    /// them, and how many older ones were let go.
    pub fn recent(&self) -> (Vec<Bounded<MAX_WARNING_BYTES>>, u64) {
        let recent = self.recent.lock().expect("recent warnings lock");
        let lines = recent
            .kept
            .iter()
            .map(|warning| Bounded::cut(warning.diagnostic()));
        (lines.collect(), recent.dropped)
    }

    fn keep(&self, warning: Warning) {
        let mut recent = self.recent.lock().expect("recent warnings lock");
        if recent.kept.len() == RECENT_KEPT {
            recent.kept.pop_front();
            recent.dropped += 1;
        }
        recent.kept.push_back(warning);
    }
}

#[cfg(test)]
mod tests {
    use bw_core::warning::LogHost;
    use url::Url;

    use super::*;

    fn texts(lines: &[Bounded<MAX_WARNING_BYTES>]) -> Vec<&str> {
        lines.iter().map(|line| line.as_str()).collect()
    }

    #[test]
    fn the_latest_hundred_are_kept_and_the_older_counted() {
        let warnings = Warnings::new();

        for number in 0..103 {
            warnings.send(format!("warning {number}"));
        }

        let (lines, dropped) = warnings.recent();
        let expected: Vec<String> = (3..103).map(|number| format!("warning {number}")).collect();
        assert_eq!(texts(&lines), expected);
        assert_eq!(dropped, 3);
    }

    #[test]
    fn a_long_warning_is_kept_cut_to_its_bound_at_a_character() {
        let warnings = Warnings::new();
        let mut receiver = warnings.receiver();

        warnings.send(format!("{}é", "a".repeat(MAX_WARNING_BYTES - 1)));

        let (lines, _) = warnings.recent();
        assert_eq!(texts(&lines), ["a".repeat(MAX_WARNING_BYTES - 1)]);
        let logged = receiver.try_recv().expect("logged");
        assert_eq!(logged.len(), MAX_WARNING_BYTES + 1, "the log keeps it whole");
    }

    #[test]
    fn a_full_ring_of_the_longest_warnings_is_a_small_part_of_a_report() {
        let warnings = Warnings::new();

        for _ in 0..=RECENT_KEPT {
            warnings.send("é".repeat(MAX_WARNING_BYTES));
        }

        let (lines, _) = warnings.recent();
        assert_eq!(lines.len(), RECENT_KEPT);
        assert!(lines.iter().all(|line| line.len() <= MAX_WARNING_BYTES));
        let bytes = serde_json::to_vec(&lines).expect("serializes").len();
        assert!(bytes < 64 * 1024, "{bytes} bytes of the report's 256 KiB");
    }

    #[test]
    fn a_host_is_logged_and_shown_to_a_report_as_its_mark() {
        let warnings = Warnings::new();
        let mut receiver = warnings.receiver();
        let url = Url::parse("https://mirror.example.org/a.iso").expect("a link");
        let host = LogHost::of(&url).expect("a host");

        warnings.send(Warning::said("job 7 is held by ").host(host));

        let (lines, _) = warnings.recent();
        assert_eq!(texts(&lines), ["job 7 is held by [host]"]);
        let logged = receiver.try_recv().expect("logged");
        assert_eq!(logged, "job 7 is held by mirror.example.org");
    }
}
