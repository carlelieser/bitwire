use std::collections::HashMap;

use crate::ids::{JobId, QueueId};
use crate::job::State;
use crate::ports::{JobRecord, QueueRecord};

/// A `Waiting` job keeps its slot: it resumes on its own when the backoff ends.
pub fn holds_slot(state: State) -> bool {
    matches!(
        state,
        State::Starting
            | State::Resolving
            | State::Active
            | State::Waiting
            | State::Verifying
            | State::PostProcessing { .. }
    )
}

/// `jobs` must be in position order, as `StatePort::jobs` returns them.
pub fn admit(queues: &[QueueRecord], jobs: &[JobRecord]) -> Vec<JobId> {
    let mut free: HashMap<QueueId, usize> = queues
        .iter()
        .filter(|queue| !queue.is_paused)
        .map(|queue| (queue.id, usize::from(queue.max_active)))
        .collect();
    for job in jobs.iter().filter(|job| holds_slot(job.status.state)) {
        if let Some(slots) = free.get_mut(&job.queue) {
            *slots = slots.saturating_sub(1);
        }
    }
    let mut admitted = Vec::new();
    for job in jobs.iter().filter(|job| job.status.state == State::Queued) {
        let Some(slots) = free.get_mut(&job.queue) else {
            continue;
        };
        if *slots > 0 {
            *slots -= 1;
            admitted.push(job.id);
        }
    }
    admitted
}

/// A job in a paused or unknown queue waits for a command, so it is not work.
pub fn has_work(queues: &[QueueRecord], jobs: &[JobRecord]) -> bool {
    let holds_one = jobs.iter().any(|job| holds_slot(job.status.state));
    holds_one || !admit(queues, jobs).is_empty()
}
