//! The jobs a result lists, as the listing rule lists them (ARCHITECTURE
//! §9.2): the first views, each encoded once, with the count and ids of
//! them all beside.

use bw_app::{Bulk, Engine, Restored};
use bw_core::api::job::JobsResult;
use bw_core::api::listing::Listing;
use bw_core::api::remove::{RemoveResult, RestoreResult};
use bw_core::api::select::Skips;
use bw_core::api::{ErrorKind, RpcError};
use bw_core::ids::JobId;
use bw_core::ports::JobRecord;
use serde_json::Value;

use crate::errors::app_error;
use crate::jobs::job_view;
use crate::select::Selected;
use crate::{Outcome, reply};

/// The views `listing` lists of `jobs`, as it encoded them.
pub(crate) fn views(engine: &Engine, jobs: &[JobRecord], listing: Listing) -> Result<Vec<Value>, RpcError> {
    listing
        .first(jobs.iter().map(|job| job_view(engine, job)))
        .map_err(|error| RpcError::new(ErrorKind::Internal, error.to_string()))
}

/// A count as the wire carries it.
pub(crate) fn count(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// What a command that changed `jobs` and skipped `skips` answers.
pub(crate) fn jobs_result(
    engine: &Engine,
    (jobs, skips): (&[JobRecord], Skips),
    listing: Listing,
) -> Outcome {
    let listed = views(engine, jobs, listing)?;
    let mut result = reply(&JobsResult {
        jobs: Vec::new(),
        changed_count: count(jobs.len()),
        ids: listing.first_ids(jobs.iter().map(|job| job.id.to_string())),
        skips,
    })?;
    result["jobs"] = Value::Array(listed);
    Ok(result)
}

/// What `job.restore` answers of the jobs it brought back.
pub(crate) fn restore_result(engine: &Engine, restored: &Restored, listing: Listing) -> Outcome {
    let listed = views(engine, &restored.jobs, listing)?;
    let missing = &restored.files_not_restored;
    let mut result = reply(&RestoreResult {
        jobs: Vec::new(),
        restored_count: count(restored.jobs.len()),
        ids: listing.first_ids(restored.jobs.iter().map(|job| job.id.to_string())),
        files_not_restored: listing
            .first(missing.iter().map(ToString::to_string))
            .map_err(|error| RpcError::new(ErrorKind::Internal, error.to_string()))?
            .into_iter()
            .filter_map(|id| match id {
                Value::String(id) => Some(id),
                _ => None,
            })
            .collect(),
        files_not_restored_count: count(missing.len()),
        remaining_count: count(restored.remaining),
        error: restored.failure.clone().map(app_error),
    })?;
    result["jobs"] = Value::Array(listed);
    Ok(result)
}

/// How many jobs a removal took off the list, the ids of the first, and
/// the jobs it skipped.
pub(crate) fn removed_result(selected: &Selected, removed: &Bulk<JobId>, listing: Listing) -> RemoveResult {
    RemoveResult {
        removed_count: count(removed.done.len()),
        ids: listing.first_ids(removed.done.iter().map(ToString::to_string)),
        trashed_count: 0,
        skips: selected.skips(&removed.skipped),
        data_kept: Vec::new(),
        data_kept_count: 0,
        undo: None,
    }
}
