use std::collections::BTreeMap;

use crate::ids::QueueId;
use crate::job::JobState;
use crate::ports::JobRecord;

/// Read together so they agree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobCounts {
    pub all: u64,
    pub states: Vec<(JobState, u64)>,
    pub queues: BTreeMap<QueueId, u64>,
    pub categories: BTreeMap<String, u64>,
}

impl JobCounts {
    /// For a store with no index to read counts by.
    pub fn of<'a>(jobs: impl IntoIterator<Item = &'a JobRecord>) -> Self {
        let mut counts = Self::default();
        let mut states: BTreeMap<u8, (JobState, u64)> = BTreeMap::new();
        for job in jobs {
            counts.all += 1;
            let state = JobState::from(job.status.state);
            states.entry(state.rank()).or_insert((state, 0)).1 += 1;
            *counts.queues.entry(job.queue).or_default() += 1;
            *counts
                .categories
                .entry(job.placement.category.clone())
                .or_default() += 1;
        }
        counts.states = states.into_values().collect();
        counts
    }
}
