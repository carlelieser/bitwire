use bw_core::id_prefix::distinguishing_length;
use bw_core::job::JobState;
use bw_core::ports::{JobCursor, JobMatch, JobOrder, JobPage, JobQuery, JobRecord};
use bw_core::search::job_words;

pub fn matches(job: &JobRecord, filter: &JobMatch) -> bool {
    let is_in_state = filter.states.is_empty() || filter.states.contains(&JobState::from(job.status.state));
    let is_in_queue = filter.queue.is_none_or(|queue| job.queue == queue);
    let is_named = filter.ids.is_empty() || filter.ids.contains(&job.id);
    let has_prefix = filter
        .id_prefix
        .as_ref()
        .is_none_or(|prefix| prefix.matches(&job.id));
    let is_listed = is_in_state && is_in_queue && is_named && has_prefix;
    let is_in_ranges =
        filter.added.contains(job.status.created_at) && filter.size.contains(job.content.total_bytes);
    let is_in_category = filter
        .category
        .as_ref()
        .is_none_or(|category| job.placement.category == *category);
    let is_kept = is_in_ranges && is_in_category;
    let is_found = filter
        .text
        .as_ref()
        .is_none_or(|text| text.is_found_in(&job_words(&job.source.name, &job.source.input)));
    is_listed && is_kept && is_found
}

pub fn page<'a>(jobs: impl Iterator<Item = &'a JobRecord>, query: &JobQuery) -> Vec<JobRecord> {
    let mut found: Vec<&JobRecord> = jobs
        .filter(|job| query.is_after_cursor(job))
        .filter(|job| matches(job, &query.filter))
        .collect();
    found.sort_by(|left, right| query.order.compare(left, right));
    found.into_iter().take(query.limit).cloned().collect()
}

pub fn listed<'a>(jobs: impl Iterator<Item = &'a JobRecord> + Clone, query: &JobQuery) -> JobPage<JobRecord> {
    let one_more = JobQuery {
        limit: query.limit.saturating_add(1),
        ..query.clone()
    };
    let mut items = page(jobs.clone(), &one_more);
    let has_more = items.len() > query.limit;
    items.truncate(query.limit);
    let next = items
        .last()
        .filter(|_| has_more)
        .map(|job| JobCursor::after(job, query.order));
    let total = query.has_total().then(|| count(jobs, &query.filter));
    JobPage { items, next, total }
}

pub fn as_ids(page: JobPage<JobRecord>, order: JobOrder) -> JobPage<JobCursor> {
    let items = page
        .items
        .iter()
        .map(|job| JobCursor::after(job, order))
        .collect();
    JobPage {
        items,
        next: page.next,
        total: page.total,
    }
}

pub fn count<'a>(jobs: impl Iterator<Item = &'a JobRecord>, filter: &JobMatch) -> u64 {
    let matching = jobs.filter(|job| matches(job, filter));
    u64::try_from(matching.count()).expect("job count fits u64")
}

pub fn id_prefix_length(stored: &[String], id: &str) -> usize {
    let before = stored.iter().filter(|other| other.as_str() < id).max();
    let after = stored.iter().filter(|other| other.as_str() > id).min();
    distinguishing_length(id, [before.map(String::as_str), after.map(String::as_str)])
}
