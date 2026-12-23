//! The jobs a result lists, as the listing rule lists them (ARCHITECTURE
//! §9.2): the first views, each encoded once, with the count and ids of
//! them all beside.

use bw_app::Engine;
use bw_core::api::job::JobsResult;
use bw_core::api::listing::Listing;
use bw_core::api::{ErrorKind, RpcError};
use bw_core::ports::JobRecord;
use serde_json::Value;

use crate::jobs::job_view;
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

/// What a command that changed `jobs` answers.
pub(crate) fn jobs_result(engine: &Engine, jobs: &[JobRecord], listing: Listing) -> Outcome {
    let listed = views(engine, jobs, listing)?;
    let mut result = reply(&JobsResult {
        jobs: Vec::new(),
        changed_count: count(jobs.len()),
        ids: listing.first_ids(jobs.iter().map(|job| job.id.to_string())),
    })?;
    result["jobs"] = Value::Array(listed);
    Ok(result)
}
