//! Rows saved before network paths were refused can still name one (#511).

use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{self, Locator};
use bw_core::ports::{AdapterFailure, DrivesPort, FailureDetail, Retry};

use crate::AppError;
use crate::actor::record_failure;
use crate::engine::Shared;
use crate::jobs::Jobs;

fn refusal(input: &Locator, drives: &dyn DrivesPort) -> Option<AdapterFailure> {
    let refused = locator::check_local(&input.to_string(), drives).err()?;
    let message = AppError::network_path(refused.input).to_string();
    let failure = AdapterFailure::new(JobErrorKind::NoSource, Retry::Fatal, message);
    Some(failure.with_detail(FailureDetail::NetworkPath))
}

/// `None` when the job is gone, which its run finds itself.
pub(crate) async fn refusal_of(shared: &Shared, id: JobId) -> Option<AdapterFailure> {
    let job = shared.jobs.get(id).await.ok()?;
    refusal(&job.source.input, &*shared.drives)
}

pub(crate) async fn fail_saved(jobs: &Jobs, drives: &dyn DrivesPort) -> Result<(), AppError> {
    let saved = jobs.state.jobs(None).await?;
    let refused: Vec<(JobId, AdapterFailure)> = saved
        .into_iter()
        .filter(|job| !job.status.state.is_terminal())
        .filter_map(|job| Some((job.id, refusal(&job.source.input, drives)?)))
        .collect();
    for (id, failure) in refused {
        record_failure(jobs, id, failure).await?;
    }
    Ok(())
}
