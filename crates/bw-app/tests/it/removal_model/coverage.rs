//! What the sequences reached, counted by name over a set of seeds, so a
//! test can say the cases it means to cover were covered.

use std::collections::BTreeMap;

use bw_app::Skip;
use bw_core::job::{PauseReason, State};
use bw_core::ports::JobRecord;
use bw_testkit::fakes::StorageOp;

/// Every case the seeds of one test must reach at least once.
pub const CASES: [&str; 46] = [
    "took queued",
    "took running",
    "took scheduled",
    "took verifying",
    "met a job placing",
    "took paused",
    "took needing input",
    "took failed",
    "took complete",
    "trashed",
    "trash refused",
    "part deleted",
    "part refused",
    "finalize refused",
    "part size refused",
    "held after commit",
    "data kept",
    "untrashed",
    "untrash refused",
    "skipped gone",
    "skipped changed",
    "skipped failed",
    "call failed",
    "restored",
    "restore answered",
    "restore after the window",
    "restore at the window's end",
    "batched",
    "crash after commit",
    "crash mid-restore",
    "crash",
    "stop",
    "added again",
    "transfer refused",
    "category dropped",
    "names clash",
    "pause all passed over",
    "paused at its unmark",
    "update refused",
    "stop beside a restore",
    "restore beside a removal into it",
    "slot passed a mark",
    "stop past its bound",
    "owed at start",
    "owed on a listed name",
    "owed cleared by a removal",
];

#[derive(Clone, Debug, Default)]
pub struct Coverage(BTreeMap<&'static str, usize>);

impl Coverage {
    pub fn count(&mut self, case: &'static str) {
        debug_assert!(CASES.contains(&case), "an unknown case: {case}");
        *self.0.entry(case).or_default() += 1;
    }

    pub fn took(&mut self, job: &JobRecord) {
        self.count(match job.state {
            State::Queued => "took queued",
            State::Waiting => "took scheduled",
            State::Verifying => "took verifying",
            State::Paused {
                reason: PauseReason::InputRequired,
                ..
            } => "took needing input",
            State::Paused { .. } => "took paused",
            State::Failed(_) => "took failed",
            State::Complete => "took complete",
            _ => "took running",
        });
    }

    pub fn storage(&mut self, op: &StorageOp) {
        let case = match (op.operation, op.outcome.is_ok()) {
            ("trash", true) => "trashed",
            ("trash", false) => "trash refused",
            ("discard", true) => "part deleted",
            ("prepare" | "discard", false) => "part refused",
            ("finalize", false) => "finalize refused",
            ("part_size", false) => "part size refused",
            _ => return,
        };
        self.count(case);
    }

    pub fn untrashed(&mut self, is_ok: bool) {
        self.count(if is_ok { "untrashed" } else { "untrash refused" });
    }

    pub fn skipped(&mut self, reason: Skip) {
        self.count(match reason {
            Skip::Gone => "skipped gone",
            Skip::StateChanged => "skipped changed",
            _ => "skipped failed",
        });
    }

    pub fn add(&mut self, other: &Self) {
        for (case, count) in &other.0 {
            *self.0.entry(case).or_default() += count;
        }
    }

    /// The cases never reached.
    pub fn missing(&self) -> Vec<&'static str> {
        CASES
            .into_iter()
            .filter(|case| !self.0.contains_key(case))
            .collect()
    }

    pub fn counts(&self) -> String {
        let counts: Vec<String> = self
            .0
            .iter()
            .map(|(case, count)| format!("{case}: {count}"))
            .collect();
        counts.join(", ")
    }
}
