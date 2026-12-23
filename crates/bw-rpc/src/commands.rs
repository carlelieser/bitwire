//! `job.get` with its includes, the job editor's and history's commands,
//! and the commands on every job at once.

use std::path::PathBuf;

use bw_app::ConnectionStatus as Live;
use bw_app::{Engine, JobChange};
use bw_core::api::RpcError;
use bw_core::api::commands::{
    ConnectionStatus, ConnectionView, GetParams, Include, RefreshParams, RetryParams, SegmentsView,
    UpdateParams,
};
use bw_core::api::job::{JobLogView, JobView, JobsResult};
use bw_core::api::request::RequestView;
use bw_core::api::select::{MAX_LISTED, MAX_LISTED_IDS, Skips};
use bw_core::ids::JobId;
use bw_core::ports::JobRecord;
use serde_json::Value;

use crate::errors::{app_error, invalid_params};
use crate::jobs::{job_id, job_view, locator, removed_result, user_checksum};
use crate::queues::queue_id;
use crate::request::{app_error_within, refused, request_change};
use crate::select::{Selected, count, skips};
use crate::{Outcome, parse, reply};

pub async fn get(engine: &Engine, params: Value) -> Outcome {
    let params: GetParams = parse(params)?;
    let id = job_id(&params.id)?;
    let has_log = params.include.contains(&Include::Log);
    if params.log_after.is_some() && !has_log {
        return Err(invalid_params("logAfter needs include: [\"log\"]"));
    }
    let (job, log) = if has_log {
        let (job, log) = engine
            .job_and_log(id, params.log_after)
            .await
            .map_err(app_error)?;
        (job, Some(log))
    } else {
        (engine.job(id).await.map_err(app_error)?, None)
    };
    let mut view = job_view(engine, &job);
    view.log = log.as_ref().map(JobLogView::from);
    if params.include.contains(&Include::Segments) {
        view.segments = Some(segments(engine, id).await?);
    }
    if params.include.contains(&Include::Connections) {
        add_connections(engine, id, &mut view).await?;
    }
    if params.include.contains(&Include::Request) {
        let context = engine.request_context(id).await.map_err(app_error)?;
        let response = engine.last_response(id).await.map_err(app_error)?;
        view.request = Some(RequestView::of(&job.input, &context, response));
    }
    reply(&view)
}

/// The job's running connections, the target, and the host's limit.
async fn add_connections(engine: &Engine, id: JobId, view: &mut JobView) -> Result<(), RpcError> {
    let open = engine.connections(id).await.map_err(app_error)?;
    let views = open.connections.iter().map(|connection| ConnectionView {
        status: status(connection.status),
        host: open.host.clone(),
        remaining: [connection.remaining.start, connection.remaining.end],
        bytes_per_second: connection.bytes_per_second,
        is_racer: connection.is_racer,
        retries: connection.retries,
    });
    view.connections = Some(views.collect());
    view.target_connections = open.target.map(wire_count);
    view.host_connection_limit = open.host_limit.map(wire_count);
    Ok(())
}

async fn segments(engine: &Engine, id: JobId) -> Result<SegmentsView, RpcError> {
    let segments = engine.segments(id).await.map_err(app_error)?;
    let pairs =
        |ranges: &[std::ops::Range<u64>]| ranges.iter().map(|range| [range.start, range.end]).collect();
    Ok(SegmentsView {
        size: segments.size,
        complete: pairs(&segments.complete),
        failed: pairs(&segments.failed),
    })
}

pub async fn update(engine: &Engine, params: Value) -> Outcome {
    let params: UpdateParams = parse(params)?;
    let request = request_change(&params.options()).map_err(refused)?;
    let change = JobChange {
        name: params.name,
        directory: params.directory.map(PathBuf::from),
        queue: params.queue.as_deref().map(queue_id).transpose()?,
        checksum: params
            .checksum
            .map(|checksum| checksum.as_deref().map(user_checksum).transpose())
            .transpose()?,
        request,
        max_connections: params.max_connections,
        conflict: params.conflict,
        download_limit: params.download_limit,
        category: params.category,
    };
    let job = engine
        .update_job(job_id(&params.id)?, change)
        .await
        .map_err(|error| app_error_within("", error))?;
    reply(&job_view(engine, &job))
}

pub async fn retry(engine: &Engine, params: Value) -> Outcome {
    let params: RetryParams = parse(params)?;
    let selected = Selected::find(engine, &params.jobs).await?;
    let retried = engine
        .retry_jobs(&selected.ids, params.is_restart)
        .await
        .map_err(app_error)?;
    jobs_result(engine, &retried.done, selected.skips(&retried.skipped))
}

pub async fn refresh_source(engine: &Engine, params: Value) -> Outcome {
    let params: RefreshParams = parse(params)?;
    let input = locator(&params.input)?;
    let job = engine
        .refresh_source(job_id(&params.id)?, input)
        .await
        .map_err(app_error)?;
    reply(&job_view(engine, &job))
}

pub async fn forget(engine: &Engine, params: Value) -> Outcome {
    let selected = Selected::find(engine, &parse(params)?).await?;
    let forgotten = engine.forget_jobs(&selected.ids).await.map_err(app_error)?;
    reply(&removed_result(&selected, &forgotten))
}

pub async fn pause_all(engine: &Engine) -> Outcome {
    let paused = engine.pause_all().await.map_err(app_error)?;
    jobs_result(engine, &paused.done, skips(&paused.skipped))
}

pub async fn resume_all(engine: &Engine) -> Outcome {
    let resumed = engine.resume_all().await.map_err(app_error)?;
    jobs_result(engine, &resumed, Skips::default())
}

/// The first [`MAX_LISTED`] changed jobs, their count, the ids of the
/// first [`MAX_LISTED_IDS`], and the jobs the command skipped.
pub fn jobs_result(engine: &Engine, jobs: &[JobRecord], skips: Skips) -> Outcome {
    let listed = jobs.iter().take(MAX_LISTED);
    reply(&JobsResult {
        jobs: listed.map(|job| job_view(engine, job)).collect(),
        changed_count: count(jobs.len()),
        ids: first_ids(jobs.iter().map(|job| job.id)),
        skips,
    })
}

/// The first [`MAX_LISTED_IDS`] of `ids`, in order, as the wire has them.
pub fn first_ids(ids: impl IntoIterator<Item = JobId>) -> Vec<String> {
    ids.into_iter()
        .take(MAX_LISTED_IDS)
        .map(|id| id.to_string())
        .collect()
}

fn wire_count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn status(live: Live) -> ConnectionStatus {
    match live {
        Live::Connecting => ConnectionStatus::Connecting,
        Live::Downloading => ConnectionStatus::Downloading,
        Live::Stalled => ConnectionStatus::Stalled,
        Live::Retrying => ConnectionStatus::Retrying,
    }
}
