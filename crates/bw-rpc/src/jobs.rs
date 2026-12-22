//! `job.*` and `engine.status`, answered from the engine.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use bw_app::{AddJob, AppError, Data, Engine, NewJob};
use bw_core::api::add::{AddInput, AddParams, AddResult};
use bw_core::api::engine::EngineStatus;
use bw_core::api::job::{DEFAULT_PAGE, JobView, ListParams, ListResult, MAX_PAGE, ProbeParams, ProbeResult};
use bw_core::api::remove::{RemoveParams, RemoveResult, RestoreParams, RestoreResult};
use bw_core::api::{ErrorCause, ErrorData, ErrorKind, RpcError};
use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::request::RequestContext;
use bw_core::scheduler::holds_slot;
use serde_json::Value;

use crate::commands::jobs_result;
use crate::queues::queue_id;
use crate::request::{app_error_within, request_context};
use crate::select::Selected;
use crate::{Outcome, parse, reply};

/// Where a call's shared options are in its params.
const OPTIONS: &str = "options";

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
        has_had_jobs: engine.has_had_jobs().await.map_err(app_error)?,
    })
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
        .map(|job| job_view(engine, job))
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
    let within = |error| app_error_within(OPTIONS, error);
    let context = request_context(&params.options).map_err(|refusal| within(AppError::RequestOption(refusal)))?;
    let probe = engine
        .probe(locator(&params.input)?, context)
        .await
        .map_err(within)?;
    reply(&ProbeResult::from(&probe))
}

/// Checks every input before adding any, so one bad input adds nothing.
pub async fn add(engine: &Engine, params: Value) -> Outcome {
    let params: AddParams = parse(params)?;
    if params.inputs.is_empty() {
        return Err(invalid_params("inputs must not be empty"));
    }
    let shared = Shared {
        context: request_context(&params.options.request())
            .map_err(|refusal| app_error_within(OPTIONS, AppError::RequestOption(refusal)))?,
        max_connections: params.options.max_connections,
    };
    let directory = params.options.directory.map(PathBuf::from);
    if directory.as_deref().is_some_and(|folder| !folder.is_absolute()) {
        return Err(RpcError::new(
            ErrorKind::InvalidInput,
            "directory must be an absolute path",
        ));
    }
    let queue = params.options.queue.as_deref().map(queue_id).transpose()?;
    let adds = params
        .inputs
        .iter()
        .map(|input| {
            let job = AddJob {
                input: locator(input.input())?,
                directory: directory.clone(),
                queue,
            };
            new_job(job, input, &shared)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let added = engine
        .add_all(adds, params.on_duplicate)
        .await
        .map_err(|error| app_error_within(OPTIONS, error))?;
    reply(&AddResult {
        jobs: added.jobs.iter().map(|job| job_view(engine, job)).collect(),
        skipped: added.skipped.iter().map(|job| job_view(engine, job)).collect(),
        request_options_not_applied: added.has_unapplied_context,
    })
}

pub async fn pause(engine: &Engine, params: Value) -> Outcome {
    let selected = Selected::find(engine, &parse(params)?).await?;
    let mut changed = Vec::new();
    for id in &selected.ids {
        changed.extend(selected.outcome(engine.pause(*id).await)?);
    }
    jobs_result(engine, &changed)
}

pub async fn resume(engine: &Engine, params: Value) -> Outcome {
    let selected = Selected::find(engine, &parse(params)?).await?;
    let mut changed = Vec::new();
    for id in &selected.ids {
        changed.extend(selected.outcome(engine.resume(*id).await)?);
    }
    jobs_result(engine, &changed)
}

pub async fn remove(engine: &Engine, params: Value) -> Outcome {
    let params: RemoveParams = parse(params)?;
    let data = match params.delete_data {
        None => Data::KeepFinished,
        Some(true) => Data::Delete,
        Some(false) => Data::Keep,
    };
    let selected = Selected::find(engine, &params.jobs).await?;
    let (mut removed, mut held) = (Vec::new(), Vec::new());
    for id in &selected.ids {
        let Some(outcome) = selected.outcome(engine.remove(*id, data).await)? else {
            continue;
        };
        removed.push(id.to_string());
        held.extend(outcome);
    }
    let undo = engine.keep_for_undo(held).map(|removal| removal.to_string());
    reply(&RemoveResult { removed, undo })
}

pub async fn restore(engine: &Engine, params: Value) -> Outcome {
    let params: RestoreParams = parse(params)?;
    let removal = params
        .undo
        .parse()
        .map_err(|_| invalid_params(format!("{:?} is not an undo id", params.undo)))?;
    let restored = engine.restore(removal).await.map_err(app_error)?;
    reply(&RestoreResult {
        jobs: restored.jobs.iter().map(|job| job_view(engine, job)).collect(),
        files_not_restored: restored
            .files_not_restored
            .iter()
            .map(ToString::to_string)
            .collect(),
    })
}

/// The job as clients see it; checksums no verifier computes show as unsupported.
pub fn job_view(engine: &Engine, job: &JobRecord) -> JobView {
    JobView::new(job, |algorithm| engine.supports(algorithm))
}

/// What every job of one `job.add` takes from its shared options.
struct Shared {
    context: RequestContext,
    max_connections: Option<u16>,
}

/// `job`, with the name and checksum `input` gives it and the shared options.
fn new_job(job: AddJob, input: &AddInput, shared: &Shared) -> Result<NewJob, RpcError> {
    let (name, checksum) = match input {
        AddInput::Input(_) => (None, None),
        AddInput::Entry(entry) => (
            entry.name.clone(),
            entry.checksum.as_deref().map(user_checksum).transpose()?,
        ),
    };
    Ok(NewJob {
        job,
        name,
        checksum,
        context: shared.context.clone(),
        max_connections: shared.max_connections,
    })
}

/// A checksum as `job.add` and `job.update` take it.
pub fn user_checksum(text: &str) -> Result<Checksum, RpcError> {
    Checksum::from_text(text, ChecksumOrigin::User).map_err(|_| {
        RpcError::new(
            ErrorKind::InvalidInput,
            format!("{text:?} is not a recognized checksum"),
        )
    })
}

pub fn job_id(text: &str) -> Result<JobId, RpcError> {
    text.parse()
        .map_err(|_| invalid_params(format!("{text:?} is not a job id")))
}

/// A URL, magnet link, `file:` URL, or absolute path.
pub fn locator(input: &str) -> Result<Locator, RpcError> {
    Locator::parse(input)
        .or_else(|error| Locator::from_path(Path::new(input.trim())).map_err(|_| error))
        .map_err(|error| RpcError::new(ErrorKind::InvalidInput, error.to_string()))
}

pub fn invalid_params(message: impl Into<String>) -> RpcError {
    RpcError::new(ErrorKind::InvalidParams, message)
}

pub fn app_error(error: AppError) -> RpcError {
    let kind = match &error {
        AppError::UnknownJob(_) | AppError::UnknownQueue(_) | AppError::UnknownRemoval(_) => {
            ErrorKind::NotFound
        }
        AppError::Duplicate(_) => ErrorKind::Duplicate,
        AppError::NotAllowed { .. } => ErrorKind::InvalidState,
        AppError::InvalidInput(_)
        | AppError::RequestOption(_)
        | AppError::NameTaken(_)
        | AppError::Adapter(_) => ErrorKind::InvalidInput,
        AppError::Unsupported(_) => ErrorKind::UnsupportedLocator,
        AppError::Storage(_) | AppError::Credentials(_) => ErrorKind::Storage,
        AppError::State(_) => ErrorKind::Internal,
    };
    let mut data = ErrorData::of(kind);
    match &error {
        AppError::Adapter(failure) | AppError::Credentials(failure) => {
            data.error = Some(ErrorCause {
                kind: failure.kind,
                status: failure.status,
                detail: failure.detail,
            });
        }
        AppError::Duplicate(job) => data.job_id = Some(job.to_string()),
        AppError::NameTaken(name) => data.taken_name = Some(name.clone()),
        AppError::Storage(storage) => data.storage = Some(storage.kind),
        AppError::RequestOption(refusal) => {
            data.field = Some(refusal.field.into());
            data.path = Some(refusal.path.clone());
        }
        _ => {}
    }
    RpcError::with_data(data, error.to_string())
}
