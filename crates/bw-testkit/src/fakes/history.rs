//! [`super::MemoryState`]'s answers to `StatePort::history`, as the SQLite
//! store's queries give them.

use std::collections::HashMap;
use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{Ageing, HistoryCut, HistoryEntry, JobRecord};
use bw_core::time::Timestamp;

/// The complete jobs of `jobs` that `cut` picks, oldest first.
pub(super) fn history(jobs: &HashMap<JobId, Arc<JobRecord>>, cut: HistoryCut) -> Vec<HistoryEntry> {
    let mut placed: Vec<HistoryEntry> = jobs.values().filter_map(|job| entry(job)).collect();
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

/// The latest believed time a complete job of `jobs` started to age at.
pub(super) fn latest_ageing_start(jobs: &HashMap<JobId, Arc<JobRecord>>) -> Option<Timestamp> {
    let is_complete = |job: &&Arc<JobRecord>| job.state == State::Complete;
    jobs.values()
        .filter(is_complete)
        .filter_map(|job| job.ageing_at)
        .max()
}

/// Starts at most `limit` of the complete jobs of `jobs` not yet ageing
/// that `ageing` takes ageing, at its time or their completion time where
/// that is later, noting its time as the one believed.
pub(super) fn start_ageing(jobs: &mut HashMap<JobId, Arc<JobRecord>>, ageing: Ageing, limit: u32) -> u64 {
    let is_taken = |entry: HistoryEntry| entry.ages_from.is_none() && entry.completion <= ageing.through;
    let mut taken: Vec<JobId> = jobs
        .values()
        .filter(|job| entry(job).is_some_and(is_taken))
        .map(|job| job.id)
        .collect();
    taken.sort_unstable();
    taken.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let at = ageing.at;
    for id in &taken {
        if let Some(job) = jobs.get_mut(id) {
            let job = Arc::make_mut(job);
            job.ages_from = Some(job.completed_at.map_or(at, |completed| completed.max(at)));
            job.ageing_at = Some(at);
        }
    }
    u64::try_from(taken.len()).unwrap_or(u64::MAX)
}

fn entry(job: &JobRecord) -> Option<HistoryEntry> {
    let is_complete = job.state == State::Complete;
    is_complete.then_some(HistoryEntry {
        job: job.id,
        completion: job.completion?,
        ages_from: job.ages_from,
    })
}
