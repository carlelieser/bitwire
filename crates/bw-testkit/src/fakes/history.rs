//! [`super::MemoryState`]'s answers to `StatePort::history` and
//! `StatePort::last_completion`, as the SQLite store's queries give them.

use bw_core::job::State;
use bw_core::ports::{HistoryCut, HistoryEntry, JobRecord};

/// The complete jobs of `jobs` that `cut` picks, oldest first.
pub(super) fn history(jobs: &[JobRecord], cut: HistoryCut) -> Vec<HistoryEntry> {
    let mut placed: Vec<HistoryEntry> = jobs.iter().filter_map(entry).collect();
    match cut {
        HistoryCut::AgedBefore(before) => {
            placed.retain(|entry| entry.ages_from.is_some_and(|at| at < before));
            placed.sort_by_key(|entry| (entry.ages_from, entry.job));
        }
        HistoryCut::BeyondNewest(count) => {
            placed.sort_by_key(|entry| entry.completion);
            let excess = placed.len().saturating_sub(count as usize);
            placed.truncate(excess);
        }
        HistoryCut::Unaged => {
            placed.retain(|entry| entry.ages_from.is_none());
            placed.sort_by_key(|entry| entry.job);
        }
    }
    placed
}

pub(super) fn last_completion(jobs: &[JobRecord]) -> Option<u64> {
    jobs.iter().filter_map(entry).map(|entry| entry.completion).max()
}

fn entry(job: &JobRecord) -> Option<HistoryEntry> {
    let is_complete = job.state == State::Complete;
    is_complete.then_some(HistoryEntry {
        job: job.id,
        completion: job.completion?,
        ages_from: job.ages_from,
    })
}
