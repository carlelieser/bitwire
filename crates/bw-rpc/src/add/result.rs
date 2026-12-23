//! What `job.add` answers: counts and ids of every job, and views of the
//! first, so the answer fits one message however many jobs it added.

use bw_app::{Added, Engine};
use bw_core::api::add::{AddResult, MAX_ADD_LISTED, MAX_ADD_LISTED_BYTES, NotAdded, NotAddedReason};
use bw_core::api::job::JobView;
use bw_core::ports::JobRecord;

use crate::jobs::job_view;

/// What `job.add` answers: the jobs it added and skipped, and the entries
/// whose request options were not applied, and those it left out.
pub(super) fn add_result(engine: &Engine, added: &Added) -> AddResult {
    AddResult {
        jobs: listed(engine, &added.jobs),
        added_count: count(added.jobs.len()),
        ids: added.jobs.iter().map(|job| job.id.to_string()).collect(),
        skipped: listed(engine, &added.skipped),
        skipped_count: count(added.skipped.len()),
        request_options_not_applied: added
            .unapplied_contexts
            .iter()
            .map(|&index| wire_index(index))
            .collect(),
        not_added: added
            .not_added
            .iter()
            .map(|&index| NotAdded {
                index: wire_index(index),
                reason: NotAddedReason::FileExists,
            })
            .collect(),
    }
}

/// The views of the first jobs, up to [`MAX_ADD_LISTED`] of them and
/// [`MAX_ADD_LISTED_BYTES`] of views.
fn listed(engine: &Engine, jobs: &[JobRecord]) -> Vec<JobView> {
    let mut bytes = 0;
    let mut views = Vec::new();
    for job in jobs.iter().take(MAX_ADD_LISTED) {
        let view = job_view(engine, job);
        let size = serde_json::to_vec(&view).map_or(usize::MAX, |encoded| encoded.len());
        bytes = size.saturating_add(bytes);
        if bytes > MAX_ADD_LISTED_BYTES {
            break;
        }
        views.push(view);
    }
    views
}

/// A count as the wire carries it.
fn count(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn wire_index(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}
