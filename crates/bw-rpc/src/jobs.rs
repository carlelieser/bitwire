//! `job.*` and `engine.status`, answered from the engine.

use std::path::Path;

use bw_app::{AppError, Bulk, Data, Engine, Group, Removal};
use bw_core::api::engine::EngineStatus;
use bw_core::api::job::{JobView, ProbeParams, ProbeResult, PublishedChecksum};
use bw_core::api::remove::{KeptData, RemoveParams, RemoveResult, RestoreParams, RestoreResult, StateGroup};
use bw_core::api::select::MAX_LISTED;
use bw_core::api::{ErrorKind, RpcError};
use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::request_rules;
use bw_core::scheduler::holds_slot;
use serde_json::Value;

use crate::commands::jobs_result;
use crate::errors::{app_error, invalid_params};
use crate::request::{app_error_within, refused, request_context};
use crate::select::{Selected, count};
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

/// Probes the input and, while discovery is on, looks for a published
/// checksum at the same time.
pub async fn probe(engine: &Engine, params: Value) -> Outcome {
    let params: ProbeParams = parse(params)?;
    let within = |error| app_error_within(OPTIONS, error);
    let mut context =
        request_context(&params.options).map_err(|refusal| within(AppError::RequestOption(refusal)))?;
    let (input, login) =
        request_rules::take_login(locator(&params.input)?).map_err(|refusal| refused(refusal.at("input")))?;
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
    let paused = engine.pause_jobs(&selected.ids).await.map_err(app_error)?;
    jobs_result(engine, &paused.done, selected.skips(&paused.skipped))
}

pub async fn resume(engine: &Engine, params: Value) -> Outcome {
    let selected = Selected::find(engine, &parse(params)?).await?;
    let resumed = engine.resume_jobs(&selected.ids).await.map_err(app_error)?;
    jobs_result(engine, &resumed.done, selected.skips(&resumed.skipped))
}

pub async fn remove(engine: &Engine, params: Value) -> Outcome {
    let params: RemoveParams = parse(params)?;
    let data = match params.delete_data {
        None => Data::KeepFinished,
        Some(true) => Data::Delete,
        Some(false) => Data::Keep,
    };
    let expect = params.expect.map(|group| match group {
        StateGroup::Finished => Group::Finished,
        StateGroup::Unfinished => Group::Unfinished,
    });
    let into = params.undo.as_deref().map(undo_id).transpose()?;
    let selected = Selected::find(engine, &params.jobs).await?;
    let removed = engine
        .remove_jobs_into(&selected.ids, Removal { data, expect }, into)
        .await
        .map_err(app_error)?;
    let kept = removed.data_kept.iter().take(MAX_LISTED);
    reply(&RemoveResult {
        undo: removed.undo.map(|removal| removal.to_string()),
        trashed_count: count(removed.trashed),
        data_kept: kept
            .map(|(job, storage)| KeptData {
                id: job.to_string(),
                storage: *storage,
            })
            .collect(),
        data_kept_count: count(removed.data_kept.len()),
        ..removed_result(&selected, &removed.jobs)
    })
}

/// The ids a removal took off the list, when no more than
/// [`MAX_LISTED`], their count, and the jobs it skipped.
pub fn removed_result(selected: &Selected, removed: &Bulk<JobId>) -> RemoveResult {
    let listed = if removed.done.len() <= MAX_LISTED {
        &removed.done[..]
    } else {
        &[]
    };
    RemoveResult {
        removed: listed.iter().map(ToString::to_string).collect(),
        removed_count: count(removed.done.len()),
        trashed_count: 0,
        skips: selected.skips(&removed.skipped),
        data_kept: Vec::new(),
        data_kept_count: 0,
        undo: None,
    }
}

pub async fn restore(engine: &Engine, params: Value) -> Outcome {
    let params: RestoreParams = parse(params)?;
    let removal = undo_id(&params.undo)?;
    let restored = engine.restore(removal).await.map_err(app_error)?;
    let jobs = if restored.jobs.len() <= MAX_LISTED {
        &restored.jobs[..]
    } else {
        &[]
    };
    let not_restored = restored.files_not_restored.iter().take(MAX_LISTED);
    reply(&RestoreResult {
        jobs: jobs.iter().map(|job| job_view(engine, job)).collect(),
        restored_count: count(restored.jobs.len()),
        files_not_restored: not_restored.map(ToString::to_string).collect(),
        files_not_restored_count: count(restored.files_not_restored.len()),
        remaining_count: count(restored.remaining),
        error: restored.failure.map(app_error),
    })
}

fn undo_id(text: &str) -> Result<RemovalId, RpcError> {
    text.parse()
        .map_err(|_| invalid_params(format!("{text:?} is not an undo id")))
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
