//! `job.*` and `engine.status`, answered from the engine.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use bw_app::{AddJob, AppError, Engine};
use bw_core::api::job::{
    AddParams, DEFAULT_PAGE, EngineStatus, IdParams, IdsParams, JobView, JobsResult, ListParams, ListResult,
    MAX_PAGE, ProbeParams, ProbeResult, RemoveResult,
};
use bw_core::api::{ErrorKind, RpcError};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::scheduler::holds_slot;
use serde_json::{Value, json};

use crate::queues::queue_id;
use crate::{Outcome, parse, reply};

pub async fn status(engine: &Engine, version: &str) -> Outcome {
    let jobs = engine.jobs().await.map_err(app_error)?;
    let count = |is_counted: fn(State) -> bool| {
        let total = jobs.iter().filter(|job| is_counted(job.state)).count();
        u32::try_from(total).unwrap_or(u32::MAX)
    };
    reply(&EngineStatus {
        version: version.to_owned(),
        running_jobs: count(holds_slot),
        queued_jobs: count(|state| state == State::Queued),
        paused_jobs: count(|state| matches!(state, State::Paused { .. })),
    })
}

pub async fn get(engine: &Engine, params: Value) -> Outcome {
    let params: IdParams = parse(params)?;
    let job = engine.job(job_id(&params.id)?).await.map_err(app_error)?;
    reply(&JobView::from(&job))
}

pub async fn list(engine: &Engine, params: Value) -> Outcome {
    let params: ListParams = parse(params)?;
    let limit = params.limit.unwrap_or(DEFAULT_PAGE);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(invalid_params(format!("limit must be 1 to {MAX_PAGE}")));
    }
    let after = params.cursor.as_deref().map(job_id).transpose()?;
    let matches = match params.query.as_deref() {
        Some(query) => Some(
            engine
                .search(query)
                .await
                .map_err(app_error)?
                .into_iter()
                .collect::<HashSet<_>>(),
        ),
        None => None,
    };
    let mut jobs = engine.jobs().await.map_err(app_error)?;
    jobs.sort_by_key(|job| job.id);
    let mut page: Vec<JobView> = jobs
        .iter()
        .filter(|job| after.is_none_or(|cursor| job.id > cursor))
        .filter(|job| matches.as_ref().is_none_or(|ids| ids.contains(&job.id)))
        .take(limit as usize + 1)
        .map(JobView::from)
        .collect();
    let has_more = page.len() > limit as usize;
    page.truncate(limit as usize);
    let next_cursor = has_more.then(|| page.last().map(|job| job.id.clone())).flatten();
    reply(&ListResult {
        jobs: page,
        next_cursor,
    })
}

pub async fn probe(engine: &Engine, params: Value) -> Outcome {
    let params: ProbeParams = parse(params)?;
    let probe = engine.probe(locator(&params.input)?).await.map_err(app_error)?;
    reply(&ProbeResult::from(&probe))
}

/// Checks every input before adding any, so one bad input adds nothing.
pub async fn add(engine: &Engine, params: Value) -> Outcome {
    let params: AddParams = parse(params)?;
    if params.inputs.is_empty() {
        return Err(invalid_params("inputs must not be empty"));
    }
    let directory = params.options.directory.map(PathBuf::from);
    if directory.as_deref().is_some_and(|folder| !folder.is_absolute()) {
        return Err(RpcError::new(
            ErrorKind::InvalidInput,
            "directory must be an absolute path",
        ));
    }
    let inputs = params
        .inputs
        .iter()
        .map(|input| locator(input))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(refused) = inputs.iter().find(|input| !engine.accepts(input)) {
        return Err(app_error(AppError::Unsupported(refused.to_string())));
    }
    let queue = params.options.queue.as_deref().map(queue_id).transpose()?;
    if let Some(queue) = queue {
        engine.queue(queue).await.map_err(app_error)?;
    }
    let mut added = Vec::with_capacity(inputs.len());
    for input in inputs {
        let job = engine
            .add(AddJob {
                input,
                directory: directory.clone(),
                queue,
            })
            .await
            .map_err(app_error)?;
        added.push(JobView::from(&job));
    }
    reply(&JobsResult { jobs: added })
}

pub async fn pause(engine: &Engine, params: Value) -> Outcome {
    let mut jobs = Vec::new();
    for id in known_ids(engine, params).await? {
        jobs.push(JobView::from(&engine.pause(id).await.map_err(app_error)?));
    }
    reply(&JobsResult { jobs })
}

pub async fn resume(engine: &Engine, params: Value) -> Outcome {
    let mut jobs = Vec::new();
    for id in known_ids(engine, params).await? {
        jobs.push(JobView::from(&engine.resume(id).await.map_err(app_error)?));
    }
    reply(&JobsResult { jobs })
}

pub async fn remove(engine: &Engine, params: Value) -> Outcome {
    let mut removed = Vec::new();
    for id in known_ids(engine, params).await? {
        engine.remove(id).await.map_err(app_error)?;
        removed.push(id.to_string());
    }
    reply(&RemoveResult { removed })
}

/// The ids in `params`, failing before any change when one is unknown.
async fn known_ids(engine: &Engine, params: Value) -> Result<Vec<JobId>, RpcError> {
    let params: IdsParams = parse(params)?;
    let ids = params
        .ids
        .iter()
        .map(|id| job_id(id))
        .collect::<Result<Vec<_>, _>>()?;
    for id in &ids {
        engine.job(*id).await.map_err(app_error)?;
    }
    Ok(ids)
}

pub fn job_id(text: &str) -> Result<JobId, RpcError> {
    text.parse()
        .map_err(|_| invalid_params(format!("{text:?} is not a job id")))
}

/// A URL, magnet link, `file:` URL, or absolute path.
fn locator(input: &str) -> Result<Locator, RpcError> {
    Locator::parse(input)
        .or_else(|error| Locator::from_path(Path::new(input.trim())).map_err(|_| error))
        .map_err(|error| RpcError::new(ErrorKind::InvalidInput, error.to_string()))
}

pub fn invalid_params(message: impl Into<String>) -> RpcError {
    RpcError::new(ErrorKind::InvalidParams, message)
}

pub fn app_error(error: AppError) -> RpcError {
    let kind = match &error {
        AppError::UnknownJob(_) | AppError::UnknownQueue(_) => ErrorKind::NotFound,
        AppError::NotAllowed { .. } => ErrorKind::InvalidState,
        AppError::InvalidInput(_) | AppError::Adapter(_) => ErrorKind::InvalidInput,
        AppError::Unsupported(_) => ErrorKind::UnsupportedLocator,
        AppError::Storage(_) => ErrorKind::Storage,
        AppError::State(_) => ErrorKind::Internal,
    };
    let mut rpc = RpcError::new(kind, error.to_string());
    if let AppError::Adapter(failure) = &error {
        rpc.data["error"] = json!({ "kind": failure.kind.name() });
    }
    rpc
}
