//! [`MemoryState`](super::MemoryState)'s job logs, under the same bounds
//! as the SQLite store's.

use std::collections::{HashMap, VecDeque};

use bw_core::ids::JobId;
use bw_core::log::{ENTRIES_KEPT, ENTRIES_PER_JOB, JobLog, LogEntry, LogEvent, LoggedEntry};

fn bound(rows: u64) -> usize {
    usize::try_from(rows).unwrap_or(usize::MAX)
}

/// Every job's log entries, by `seq`, with how many each job has, so an
/// append costs as the job's own entries do.
#[derive(Clone, Debug, Default)]
pub(super) struct MemoryLog {
    entries: VecDeque<(JobId, LoggedEntry)>,
    counts: HashMap<JobId, usize>,
    last_seq: u64,
}

impl MemoryLog {
    /// Appends, or merges into the job's newest entry when `entry` repeats
    /// it, then drops the oldest rows past the bounds.
    pub fn append(&mut self, job: JobId, entry: LogEntry) {
        let newest = self.newest(job);
        let merged = newest.and_then(|at| self.entries[at].1.entry.merged(&entry));
        if let (Some(at), Some(_)) = (newest, &merged) {
            self.entries.remove(at);
            self.count(job, -1);
        }
        self.last_seq += 1;
        let seq = self.last_seq;
        let entry = merged.unwrap_or(entry);
        self.entries.push_back((job, LoggedEntry { seq, entry }));
        self.count(job, 1);
        self.trim(job);
    }

    /// Puts back entries with their `seq`, then drops the oldest rows past
    /// the bounds.
    pub fn put(&mut self, job: JobId, entries: Vec<LoggedEntry>) {
        if entries.is_empty() {
            return;
        }
        self.count(job, isize::try_from(entries.len()).unwrap_or(isize::MAX));
        self.entries
            .extend(entries.into_iter().map(|logged| (job, logged)));
        self.entries
            .make_contiguous()
            .sort_by_key(|(_, logged)| logged.seq);
        self.trim(job);
    }

    /// Where the job's newest entry is.
    fn newest(&self, job: JobId) -> Option<usize> {
        if !self.counts.contains_key(&job) {
            return None;
        }
        self.entries.iter().rposition(|(owner, _)| *owner == job)
    }

    fn count(&mut self, job: JobId, change: isize) {
        let count = self.counts.entry(job).or_default();
        *count = count.saturating_add_signed(change);
        if *count == 0 {
            self.counts.remove(&job);
        }
    }

    /// Keeps the job's newest [`ENTRIES_PER_JOB`], then the newest
    /// [`ENTRIES_KEPT`] of all.
    fn trim(&mut self, job: JobId) {
        let of_job = self.counts.get(&job).copied().unwrap_or(0);
        let mut excess = of_job.saturating_sub(bound(ENTRIES_PER_JOB));
        if excess > 0 {
            self.count(job, -isize::try_from(excess).unwrap_or(isize::MAX));
            self.entries.retain(|(owner, _)| {
                let is_dropped = *owner == job && excess > 0;
                excess -= usize::from(is_dropped);
                !is_dropped
            });
        }
        while self.entries.len() > bound(ENTRIES_KEPT) {
            if let Some((owner, _)) = self.entries.pop_front() {
                self.count(owner, -1);
            }
        }
    }

    pub fn remove(&mut self, job: JobId) {
        if self.counts.remove(&job).is_some() {
            self.entries.retain(|(owner, _)| *owner != job);
        }
    }

    pub fn of_job(&self, job: JobId, after: Option<u64>) -> JobLog {
        let has_entries = self.counts.contains_key(&job);
        let mut entries = self
            .entries
            .iter()
            .filter(|(owner, _)| has_entries && *owner == job);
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
