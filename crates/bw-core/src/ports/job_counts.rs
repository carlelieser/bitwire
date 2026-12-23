//! How many jobs the sidebar counts in each place (FEATURES §5 "Sidebar").

use std::collections::BTreeMap;

use crate::ids::QueueId;
use crate::job::JobState;
use crate::ports::JobRecord;

/// The jobs there are in all, in each state, in each queue, and in each
/// category, read together. A state, queue, or category without a job has
/// no entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobCounts {
    pub all: u64,
    /// By the state's [rank](JobState::rank), a job's place in its life.
    pub states: Vec<(JobState, u64)>,
    pub queues: BTreeMap<QueueId, u64>,
    pub categories: BTreeMap<String, u64>,
}

impl JobCounts {
    /// The counts of `jobs`, which a store with no index to read counts by.
    pub fn of<'a>(jobs: impl IntoIterator<Item = &'a JobRecord>) -> Self {
        let mut counts = Self::default();
        let mut states: BTreeMap<u8, (JobState, u64)> = BTreeMap::new();
        for job in jobs {
            counts.all += 1;
            let state = JobState::from(job.state);
            states.entry(state.rank()).or_insert((state, 0)).1 += 1;
            *counts.queues.entry(job.queue).or_default() += 1;
            *counts.categories.entry(job.category.clone()).or_default() += 1;
        }
        counts.states = states.into_values().collect();
        counts
    }
}
