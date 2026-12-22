//! Finding the jobs a command's `ids` or `filter` selects.

use bw_app::{AppError, Engine};
use bw_core::api::RpcError;
use bw_core::api::job::JobState;
use bw_core::api::select::{JobFilter, Selection};
use bw_core::ids::{JobId, QueueId};
use bw_core::ports::JobRecord;

use crate::errors::{app_error, invalid_params};
use crate::jobs::job_id;
use crate::queues::queue_id;
use crate::request::app_error_within;

pub struct Selected {
    pub ids: Vec<JobId>,
    is_filtered: bool,
}

impl Selected {
    /// The selected jobs; fails before any change when an id is unknown.
    pub async fn find(engine: &Engine, selection: &Selection) -> Result<Self, RpcError> {
        match (&selection.ids, &selection.filter) {
            (Some(ids), None) => Ok(Self {
                ids: known(engine, ids).await?,
                is_filtered: false,
            }),
            (None, Some(filter)) => Ok(Self {
                ids: matching(engine, filter).await?,
                is_filtered: true,
            }),
            _ => Err(invalid_params("give ids or filter, and not both")),
        }
    }

    /// What a command did to one job. A job the filter picked is passed
    /// over when the command does not apply to it, or it is gone by now.
    pub fn outcome<Done>(&self, outcome: Result<Done, AppError>) -> Result<Option<Done>, RpcError> {
        match outcome {
            Err(AppError::NotAllowed { .. } | AppError::UnknownJob(_)) if self.is_filtered => Ok(None),
            outcome => outcome.map(Some).map_err(app_error),
        }
    }
}

async fn known(engine: &Engine, ids: &[String]) -> Result<Vec<JobId>, RpcError> {
    let ids = ids.iter().map(|id| job_id(id)).collect::<Result<Vec<_>, _>>()?;
    for id in &ids {
        engine.job(*id).await.map_err(app_error)?;
    }
    Ok(ids)
}

async fn matching(engine: &Engine, filter: &JobFilter) -> Result<Vec<JobId>, RpcError> {
    let queue = filter.queue.as_deref().map(queue_id).transpose()?;
    if let Some(queue) = queue {
        engine.queue(queue).await.map_err(app_error)?;
    }
    if let Some(category) = &filter.category {
        engine
            .check_category(category)
            .map_err(|error| app_error_within("filter", error))?;
    }
    if *filter == JobFilter::default() {
        return Err(invalid_params("filter needs a state, a queue, or a category"));
    }
    let jobs = engine.jobs().await.map_err(app_error)?;
    let picked = jobs.iter().filter(|job| matches(job, queue, filter));
    Ok(picked.map(|job| job.id).collect())
}

fn matches(job: &JobRecord, queue: Option<QueueId>, filter: &JobFilter) -> bool {
    let is_in_category = filter
        .category
        .as_ref()
        .is_none_or(|category| job.category == *category);
    let is_in_state = filter
        .state
        .is_none_or(|state| JobState::from(job.state) == state);
    queue.is_none_or(|queue| job.queue == queue) && is_in_state && is_in_category
}
