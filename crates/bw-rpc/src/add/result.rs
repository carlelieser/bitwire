//! What `job.add` answers: counts and ids of every job, and views of the
//! first, so the answer fits one message however many jobs it added.

use bw_app::{Added, Engine};
use bw_core::api::add::{AddResult, NotAdded, NotAddedReason};
use bw_core::api::listing::Listing;
use bw_core::api::{ErrorKind, RpcError};
use bw_core::ports::JobRecord;
use serde_json::Value;

use crate::jobs::job_view;
use crate::{Outcome, reply};

/// What `job.add` answers: the jobs it added and skipped, and the entries
/// whose request options were not applied, and those it left out. The
/// views `listing` lists go in as it encoded them, so each is encoded once.
pub(super) fn add_result(engine: &Engine, added: &Added, listing: Listing) -> Outcome {
    let views = |jobs: &[JobRecord]| {
        listing
            .first(jobs.iter().map(|job| job_view(engine, job)))
            .map_err(|error| RpcError::new(ErrorKind::Internal, error.to_string()))
    };
    let jobs = views(&added.jobs)?;
    let skipped = views(&added.skipped)?;
    let mut result = reply(&counted(added))?;
    result["jobs"] = Value::Array(jobs);
    if !skipped.is_empty() {
        result["skipped"] = Value::Array(skipped);
    }
    Ok(result)
}

/// The result without its views.
fn counted(added: &Added) -> AddResult {
    AddResult {
        jobs: Vec::new(),
        added_count: count(added.jobs.len()),
        ids: added.jobs.iter().map(|job| job.id.to_string()).collect(),
        skipped: Vec::new(),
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

/// A count as the wire carries it.
fn count(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn wire_index(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}
