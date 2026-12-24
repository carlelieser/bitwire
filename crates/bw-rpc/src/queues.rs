//! `queue.*` and `job.move`, answered from the engine.

use bw_app::{Engine, NewQueue, Placement, QueueChange, QueuePlacement};
use bw_core::api::commands::Edge;
use bw_core::api::job::MoveParams;
use bw_core::api::listing::Listing;
use bw_core::api::queue::{
    QueueCreateParams, QueueIdParams, QueueListResult, QueueMoveParams, QueueUpdateParams, QueueView,
};
use bw_core::api::{ErrorKind, RpcError};
use bw_core::ids::QueueId;
use bw_core::ports::QueueRecord;
use serde_json::Value;

use crate::errors::{app_error, invalid_params};
use crate::jobs::{folder, job_id};
use crate::listed::jobs_result;
use crate::select::Selected;
use crate::{Outcome, parse, reply};

pub fn view(queue: &QueueRecord, default: QueueId) -> QueueView {
    QueueView {
        id: queue.id.to_string(),
        name: queue.name.clone(),
        max_active: queue.max_active,
        directory: queue
            .directory
            .as_ref()
            .map(|folder| folder.display().to_string()),
        is_paused: queue.is_paused,
        is_default: queue.id == default,
        download_limit: queue.download_limit,
    }
}

/// Answers a `queue.*` method.
pub async fn call(engine: &Engine, method: &str, params: Value) -> Outcome {
    match method {
        "queue.list" => list(engine).await,
        "queue.create" => create(engine, params).await,
        "queue.update" => update(engine, params).await,
        "queue.remove" => remove(engine, params).await,
        "queue.pause" => pause(engine, params).await,
        "queue.resume" => resume(engine, params).await,
        "queue.move" => move_queue(engine, params).await,
        _ => Err(RpcError::new(
            ErrorKind::Internal,
            format!("{method} has no handler"),
        )),
    }
}

async fn list(engine: &Engine) -> Outcome {
    let queues = engine.queues().await.map_err(app_error)?;
    listed(engine, &queues)
}

/// `queue.move`.
async fn move_queue(engine: &Engine, params: Value) -> Outcome {
    let params: QueueMoveParams = parse(params)?;
    let placement = match (params.to, params.before.as_deref()) {
        (Some(Edge::Top), None) => QueuePlacement::Top,
        (Some(Edge::Bottom), None) => QueuePlacement::Bottom,
        (None, Some(before)) => QueuePlacement::Before(queue_id(before)?),
        (Some(_), Some(_)) => return Err(invalid_params("give to or before, not both")),
        (None, None) => return Err(invalid_params("give to or before")),
    };
    let queues = engine
        .move_queue(queue_id(&params.id)?, placement)
        .await
        .map_err(app_error)?;
    listed(engine, &queues)
}

fn listed(engine: &Engine, queues: &[QueueRecord]) -> Outcome {
    let default = engine.default_queue();
    let queues = queues.iter().map(|queue| view(queue, default)).collect();
    reply(&QueueListResult { queues })
}

async fn create(engine: &Engine, params: Value) -> Outcome {
    let params: QueueCreateParams = parse(params)?;
    let new = NewQueue {
        name: params.name,
        max_active: params.max_active,
        directory: params.directory.as_deref().map(folder).transpose()?,
        download_limit: params.download_limit,
    };
    let queue = engine.create_queue(new).await.map_err(app_error)?;
    reply(&view(&queue, engine.default_queue()))
}

async fn update(engine: &Engine, params: Value) -> Outcome {
    let params: QueueUpdateParams = parse(params)?;
    let change = QueueChange {
        name: params.name,
        max_active: params.max_active,
        directory: params
            .directory
            .map(|given| given.as_deref().map(folder).transpose())
            .transpose()?,
        download_limit: params.download_limit,
    };
    let queue = engine
        .update_queue(queue_id(&params.id)?, change)
        .await
        .map_err(app_error)?;
    reply(&view(&queue, engine.default_queue()))
}

async fn remove(engine: &Engine, params: Value) -> Outcome {
    let params: QueueIdParams = parse(params)?;
    engine
        .remove_queue(queue_id(&params.id)?)
        .await
        .map_err(app_error)?;
    Ok(Value::Null)
}

async fn pause(engine: &Engine, params: Value) -> Outcome {
    let params: QueueIdParams = parse(params)?;
    let queue = engine
        .pause_queue(queue_id(&params.id)?)
        .await
        .map_err(app_error)?;
    reply(&view(&queue, engine.default_queue()))
}

async fn resume(engine: &Engine, params: Value) -> Outcome {
    let params: QueueIdParams = parse(params)?;
    let queue = engine
        .resume_queue(queue_id(&params.id)?)
        .await
        .map_err(app_error)?;
    reply(&view(&queue, engine.default_queue()))
}

/// `job.move`.
pub async fn move_jobs(engine: &Engine, params: Value, listing: Listing) -> Outcome {
    let params: MoveParams = parse(params)?;
    let selected = Selected::find(engine, &params.jobs).await?;
    let ids = &selected.ids;
    let placement = placement(params.to, params.before.as_deref())?;
    let moved = match (params.queue.as_deref().map(queue_id).transpose()?, placement) {
        (Some(queue), placement) => {
            let placement = placement.unwrap_or(Placement::Bottom);
            engine.move_jobs(ids, queue, placement).await
        }
        (None, Some(placement)) => engine.reorder(ids, placement).await,
        (None, None) => return Err(invalid_params("give queue, to, or before")),
    }
    .map_err(app_error)?;
    let skips = selected.skips(&moved.skipped);
    jobs_result(engine, (&moved.done, skips), listing)
}

/// Where `to` or `before` puts jobs; `None` when neither is given.
fn placement(to: Option<Edge>, before: Option<&str>) -> Result<Option<Placement>, RpcError> {
    match (to, before) {
        (Some(_), Some(_)) => Err(invalid_params("give to or before, not both")),
        (Some(Edge::Top), None) => Ok(Some(Placement::Top)),
        (Some(Edge::Bottom), None) => Ok(Some(Placement::Bottom)),
        (None, Some(before)) => Ok(Some(Placement::Before(job_id(before)?))),
        (None, None) => Ok(None),
    }
}

pub fn queue_id(text: &str) -> Result<QueueId, RpcError> {
    text.parse()
        .map_err(|_| invalid_params(format!("{text:?} is not a queue id")))
}
