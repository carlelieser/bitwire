//! `job.*` and `engine.status`, answered from the engine.

use std::collections::HashSet;
use std::path::Path;

use bw_app::{AppError, Data, Engine};
use bw_core::api::engine::EngineStatus;
use bw_core::api::job::{
    DEFAULT_PAGE, JobView, ListParams, ListResult, MAX_PAGE, ProbeParams, ProbeResult, PublishedChecksum,
};
use bw_core::api::remove::{RemoveParams, RemoveResult, RestoreParams, RestoreResult};
use bw_core::api::{ErrorCause, ErrorData, ErrorKind, RpcError};
use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::request_rules;
use bw_core::scheduler::holds_slot;
use serde_json::Value;

use crate::commands::jobs_result;
use crate::request::{app_error_within, request_context};
use crate::select::Selected;
use crate::{Outcome, parse, reply};

/// Where a call's shared options are in its params.
pub const OPTIONS: &str = "options";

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

/// Probes the input and, while discovery is on, looks for a published
/// checksum at the same time.
pub async fn probe(engine: &Engine, params: Value) -> Outcome {
    let params: ProbeParams = parse(params)?;
    let within = |error| app_error_within(OPTIONS, error);
    let mut context =
        request_context(&params.options).map_err(|refusal| within(AppError::RequestOption(refusal)))?;
    let (input, login) = request_rules::take_login(locator(&params.input)?);
    if context.credentials.is_none() {
        context.credentials = login;
    }
    let (probe, published) = tokio::join!(
        engine.probe(input.clone(), context),
        engine.published_checksum(&input)
    );
    reply(&ProbeResult {
        published_checksum: published.as_ref().map(PublishedChecksum::from),
        ..ProbeResult::from(&probe.map_err(within)?)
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

/// A checksum as `job.add` and `job.update` take it.
pub fn user_checksum(text: &str) -> Result<Checksum, RpcError> {
    Checksum::from_text(text, ChecksumOrigin::User).map_err(|_| {
        RpcError::new(
            ErrorKind::InvalidInput,
            format!("{text:?} is not a recognized checksum"),
        )
    })
}

pub fn published_checksum(text: &str) -> Result<Checksum, RpcError> {
    Checksum::from_text(text, ChecksumOrigin::Sidecar).map_err(|_| {
        RpcError::new(
            ErrorKind::InvalidInput,
            format!("{text:?} is not a recognized published checksum"),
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
        | AppError::Limit(_)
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
                challenge: failure.challenge.as_deref().cloned(),
            });
        }
        AppError::Duplicate(job) => data.job_id = Some(job.to_string()),
        AppError::NameTaken(name) => data.taken_name = Some(name.clone()),
        AppError::Storage(storage) => data.storage = Some(storage.kind),
        AppError::RequestOption(refusal) => {
            data.field = Some(refusal.field.into());
            data.path = Some(refusal.path.clone());
        }
        AppError::Limit(refusal) => {
            data.field = Some(refusal.field.into());
            data.rule = Some(refusal.rule);
        }
        _ => {}
    }
    RpcError::with_data(data, error.to_string())
}
