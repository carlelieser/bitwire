//! `job.*` and `engine.status`, answered from the engine.

use std::path::{Path, PathBuf};

use bw_app::{AppError, Data, Engine};
use bw_core::api::engine::EngineStatus;
use bw_core::api::job::{JobView, ProbeParams, ProbeResult, PublishedChecksum};
use bw_core::api::listing::Listing;
use bw_core::api::remove::{RemoveParams, RemoveResult, RestoreParams, RestoreResult};
use bw_core::api::{ErrorKind, RpcError};
use bw_core::checksum::{Checksum, ChecksumOrigin, MAX_CHECKSUM_TEXT_BYTES};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::request_rules;
use bw_core::scheduler::holds_slot;
use bw_core::text_bounds::{self, JobText};
use serde_json::Value;

use crate::errors::{app_error, invalid_params, too_long};
use crate::listed::jobs_result;
use crate::request::{app_error_within, refused, request_context};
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

pub async fn pause(engine: &Engine, params: Value, listing: Listing) -> Outcome {
    let selected = Selected::find(engine, &parse(params)?).await?;
    let mut changed = Vec::new();
    for id in &selected.ids {
        changed.extend(selected.outcome(engine.pause(*id).await)?);
    }
    jobs_result(engine, &changed, listing)
}

pub async fn resume(engine: &Engine, params: Value, listing: Listing) -> Outcome {
    let selected = Selected::find(engine, &parse(params)?).await?;
    let mut changed = Vec::new();
    for id in &selected.ids {
        changed.extend(selected.outcome(engine.resume(*id).await)?);
    }
    jobs_result(engine, &changed, listing)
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
    checksum(text, ChecksumOrigin::User, "checksum")
}

pub fn published_checksum(text: &str) -> Result<Checksum, RpcError> {
    checksum(text, ChecksumOrigin::Sidecar, "published checksum")
}

/// `text` as a checksum from `origin`; a refusal quotes it only when it is
/// no longer than a checksum can be.
fn checksum(text: &str, origin: ChecksumOrigin, what: &str) -> Result<Checksum, RpcError> {
    Checksum::from_text(text, origin).map_err(|_| {
        let message = if text.len() > MAX_CHECKSUM_TEXT_BYTES {
            format!("the {what} is longer than any recognized one")
        } else {
            format!("{text:?} is not a recognized {what}")
        };
        RpcError::new(ErrorKind::InvalidInput, message)
    })
}

pub fn job_id(text: &str) -> Result<JobId, RpcError> {
    text.parse()
        .map_err(|_| invalid_params(format!("{text:?} is not a job id")))
}

/// A URL, magnet link, `file:` URL, or absolute path, given as `input`.
pub fn locator(input: &str) -> Result<Locator, RpcError> {
    locator_at(input, "input")
}

/// A URL, magnet link, `file:` URL, or absolute path, refused at `path`
/// when it is longer than a job's link may be, as given or as a view
/// would show it; that refusal never quotes it.
pub fn locator_at(input: &str, path: &str) -> Result<Locator, RpcError> {
    text_bounds::check(JobText::Input, input).map_err(|refusal| too_long(refusal, path))?;
    let link = Locator::parse(input)
        .or_else(|error| Locator::from_path(Path::new(input.trim())).map_err(|_| error))
        .map_err(|error| RpcError::new(ErrorKind::InvalidInput, error.to_string()))?;
    text_bounds::check_input(&link).map_err(|refusal| too_long(refusal, path))?;
    Ok(link)
}

/// A folder given as `directory`, refused when longer than a job's may be.
pub fn folder(text: &str) -> Result<PathBuf, RpcError> {
    text_bounds::check(JobText::Directory, text).map_err(|refusal| too_long(refusal, "directory"))?;
    Ok(PathBuf::from(text))
}
