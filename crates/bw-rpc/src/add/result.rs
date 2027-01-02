use bw_app::{Added, Engine};
use bw_core::api::add::{AddResult, NotAdded, NotAddedReason, Repeat, SameAdd};
use bw_core::api::listing::Listing;
use serde_json::Value;

use crate::listed::{count, views};
use crate::{Outcome, reply};

/// Views are encoded once, so the answer fits one message however many jobs
/// were added.
pub(super) fn add_result(engine: &Engine, added: &Added, listing: Listing) -> Outcome {
    let jobs = views(engine, &added.jobs, listing)?;
    let skipped = views(engine, &added.skipped, listing)?;
    let mut result = reply(&counted(added))?;
    result["jobs"] = Value::Array(jobs);
    if !skipped.is_empty() {
        result["skipped"] = Value::Array(skipped);
    }
    Ok(result)
}

fn counted(added: &Added) -> AddResult {
    AddResult {
        jobs: Vec::new(),
        added_count: count(added.jobs.len()),
        ids: added.jobs.iter().map(|job| job.id.to_string()).collect(),
        skipped: Vec::new(),
        skipped_count: count(added.skipped.len()),
        skipped_ids: added.skipped.iter().map(|job| job.id.to_string()).collect(),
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
        same_add: added
            .same_add
            .iter()
            .map(|(index, job)| SameAdd {
                index: wire_index(*index),
                id: job.to_string(),
            })
            .collect(),
        repeats: added
            .repeats
            .iter()
            .map(|(index, of)| Repeat {
                index: wire_index(*index),
                of: wire_index(*of),
            })
            .collect(),
    }
}

fn wire_index(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}
