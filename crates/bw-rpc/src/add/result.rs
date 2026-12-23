//! What `job.add` answers.

use bw_app::{Added, Engine};
use bw_core::api::add::{AddResult, NotAdded, NotAddedReason};

use crate::jobs::job_view;

/// What `job.add` answers: the jobs it added and skipped, and the entries
/// whose request options were not applied, and those it left out.
pub(super) fn add_result(engine: &Engine, added: &Added) -> AddResult {
    AddResult {
        jobs: added.jobs.iter().map(|job| job_view(engine, job)).collect(),
        skipped: added.skipped.iter().map(|job| job_view(engine, job)).collect(),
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

fn wire_index(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}
