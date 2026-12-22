//! [`JobMatch`] in memory, by the same search words as every store.

use bw_core::job::JobState;
use bw_core::ports::{JobMatch, JobRecord};
use bw_core::search::job_words;

pub fn matches(job: &JobRecord, filter: &JobMatch) -> bool {
    let is_in_state = filter.states.is_empty() || filter.states.contains(&JobState::from(job.state));
    let is_in_queue = filter.queue.is_none_or(|queue| job.queue == queue);
    let is_listed = is_in_state && is_in_queue;
    let is_in_ranges = filter.added.contains(job.created_at) && filter.size.contains(job.total_bytes);
    let is_in_category = filter
        .category
        .as_ref()
        .is_none_or(|category| job.category == *category);
    let is_kept = is_in_ranges && is_in_category;
    let is_found = filter
        .text
        .as_ref()
        .is_none_or(|text| text.is_found_in(&job_words(&job.name, &job.input)));
    is_listed && is_kept && is_found
}
