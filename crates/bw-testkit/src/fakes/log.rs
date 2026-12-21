//! [`MemoryState`](super::MemoryState)'s job logs, under the same bounds
//! as the SQLite store's.

use bw_core::ids::JobId;
use bw_core::log::{ENTRIES_KEPT, ENTRIES_PER_JOB, JobLog, LogEntry, LogEvent, LoggedEntry};

/// Every job's log entries, by `seq`.
#[derive(Clone, Debug, Default)]
pub(super) struct MemoryLog {
    entries: Vec<(JobId, LoggedEntry)>,
    last_seq: u64,
}

impl MemoryLog {
    /// Appends, then keeps the job's newest [`ENTRIES_PER_JOB`] and the
    /// entries of the newest [`ENTRIES_KEPT`] appends.
    pub fn append(&mut self, job: JobId, entry: LogEntry) {
        self.last_seq += 1;
        let seq = self.last_seq;
        self.entries.push((job, LoggedEntry { seq, entry }));
        let kept = self.entries.iter().filter(|(owner, _)| *owner == job).count();
        if u64::try_from(kept).unwrap_or(u64::MAX) > ENTRIES_PER_JOB
            && let Some(oldest) = self.entries.iter().position(|(owner, _)| *owner == job)
        {
            self.entries.remove(oldest);
        }
        let stale = self
            .entries
            .partition_point(|(_, logged)| logged.seq + ENTRIES_KEPT <= seq);
        self.entries.drain(..stale);
    }

    /// Puts back entries with their `seq`.
    pub fn put(&mut self, job: JobId, entries: Vec<LoggedEntry>) {
        self.entries
            .extend(entries.into_iter().map(|logged| (job, logged)));
        self.entries.sort_by_key(|(_, logged)| logged.seq);
    }

    pub fn remove(&mut self, job: JobId) {
        self.entries.retain(|(owner, _)| *owner != job);
    }

    pub fn of_job(&self, job: JobId, after: Option<u64>) -> JobLog {
        let mut entries = self.entries.iter().filter(|(owner, _)| *owner == job);
        let has_earlier = entries
            .clone()
            .next()
            .is_some_and(|(_, oldest)| oldest.entry.event != LogEvent::Added);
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
