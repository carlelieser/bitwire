//! [`JobMatch`] in memory, by the same search words as every store.

use bw_core::job::JobState;
use bw_core::ports::{JobMatch, JobQuery, JobRecord};
use bw_core::search::job_words;

pub fn matches(job: &JobRecord, filter: &JobMatch) -> bool {
    let is_in_state = filter.states.is_empty() || filter.states.contains(&JobState::from(job.state));
    let is_in_queue = filter.queue.is_none_or(|queue| job.queue == queue);
    let is_named = filter.ids.is_empty() || filter.ids.contains(&job.id);
    let is_listed = is_in_state && is_in_queue && is_named;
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

/// The page of `jobs` that `query` reads, in its order.
pub fn page(jobs: &[JobRecord], query: &JobQuery) -> Vec<JobRecord> {
    let mut found: Vec<&JobRecord> = jobs
        .iter()
        .filter(|job| query.is_after_cursor(job))
        .filter(|job| matches(job, &query.filter))
        .collect();
    found.sort_by(|left, right| query.order.compare(left, right));
    found.into_iter().take(query.limit).cloned().collect()
}

/// How many of `jobs` `filter` matches.
pub fn count(jobs: &[JobRecord], filter: &JobMatch) -> u64 {
    let matching = jobs.iter().filter(|job| matches(job, filter));
    u64::try_from(matching.count()).expect("job count fits u64")
}
