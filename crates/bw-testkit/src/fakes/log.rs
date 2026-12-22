//! [`MemoryState`](super::MemoryState)'s job logs, under the same bounds
//! as the SQLite store's.

use bw_core::ids::JobId;
use bw_core::log::{ENTRIES_KEPT, ENTRIES_PER_JOB, JobLog, LogEntry, LogEvent, LoggedEntry};

fn bound(rows: u64) -> usize {
    usize::try_from(rows).unwrap_or(usize::MAX)
}

/// Every job's log entries, by `seq`.
#[derive(Clone, Debug, Default)]
pub(super) struct MemoryLog {
    entries: Vec<(JobId, LoggedEntry)>,
    last_seq: u64,
}

impl MemoryLog {
    /// Appends, or merges into the job's newest entry when `entry` repeats
    /// it, then drops the oldest rows past the bounds.
    pub fn append(&mut self, job: JobId, entry: LogEntry) {
        let newest = self.entries.iter().rposition(|(owner, _)| *owner == job);
        let merged = newest.and_then(|at| self.entries[at].1.entry.merged(&entry));
        if let (Some(at), Some(_)) = (newest, &merged) {
            self.entries.remove(at);
        }
        self.last_seq += 1;
        let seq = self.last_seq;
        let entry = merged.unwrap_or(entry);
        self.entries.push((job, LoggedEntry { seq, entry }));
        self.trim(job);
    }

    /// Puts back entries with their `seq`, then drops the oldest rows past
    /// the bounds.
    pub fn put(&mut self, job: JobId, entries: Vec<LoggedEntry>) {
        self.entries
            .extend(entries.into_iter().map(|logged| (job, logged)));
        self.entries.sort_by_key(|(_, logged)| logged.seq);
        self.trim(job);
    }

    /// Keeps the job's newest [`ENTRIES_PER_JOB`], then the newest
    /// [`ENTRIES_KEPT`] of all.
    fn trim(&mut self, job: JobId) {
        let of_job = self.entries.iter().filter(|(owner, _)| *owner == job).count();
        let mut excess = of_job.saturating_sub(bound(ENTRIES_PER_JOB));
        self.entries.retain(|(owner, _)| {
            let is_dropped = *owner == job && excess > 0;
            excess -= usize::from(is_dropped);
            !is_dropped
        });
        let overall = self.entries.len().saturating_sub(bound(ENTRIES_KEPT));
        self.entries.drain(..overall);
    }

    pub fn remove(&mut self, job: JobId) {
        self.entries.retain(|(owner, _)| *owner != job);
    }

    pub fn of_job(&self, job: JobId, after: Option<u64>) -> JobLog {
        let mut entries = self.entries.iter().filter(|(owner, _)| *owner == job);
        let has_earlier = entries
            .clone()
            .next()
            .is_none_or(|(_, oldest)| oldest.entry.event != LogEvent::Added);
        JobLog {
            entries: entries
                .by_ref()
                .filter(|(_, logged)| after.is_none_or(|after| logged.seq > after))
                .map(|(_, logged)| logged.clone())
                .collect(),
            has_earlier,
        }
    }
}
