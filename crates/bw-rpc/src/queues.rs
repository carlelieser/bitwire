//! `queue.*` and `job.move`, answered from the engine.

use std::path::PathBuf;

use bw_app::{Engine, NewQueue, QueueChange};
use bw_core::api::RpcError;
use bw_core::api::job::{JobView, JobsResult, MoveParams};
use bw_core::api::queue::{QueueCreateParams, QueueIdParams, QueueListResult, QueueUpdateParams, QueueView};
use bw_core::ids::{JobId, QueueId};
use bw_core::ports::QueueRecord;
use serde_json::Value;

use crate::jobs::{app_error, invalid_params, job_id};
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
    }
}

pub async fn list(engine: &Engine) -> Outcome {
    let queues = engine.queues().await.map_err(app_error)?;
    let default = engine.default_queue();
    let queues = queues.iter().map(|queue| view(queue, default)).collect();
    reply(&QueueListResult { queues })
}

pub async fn create(engine: &Engine, params: Value) -> Outcome {
    let params: QueueCreateParams = parse(params)?;
    let new = NewQueue {
        name: params.name,
        max_active: params.max_active,
        directory: params.directory.map(PathBuf::from),
    };
    let queue = engine.create_queue(new).await.map_err(app_error)?;
    reply(&view(&queue, engine.default_queue()))
}

pub async fn update(engine: &Engine, params: Value) -> Outcome {
    let params: QueueUpdateParams = parse(params)?;
    let change = QueueChange {
        name: params.name,
        max_active: params.max_active,
        directory: params.directory.map(|folder| folder.map(PathBuf::from)),
    };
    let queue = engine
        .update_queue(queue_id(&params.id)?, change)
        .await
        .map_err(app_error)?;
    reply(&view(&queue, engine.default_queue()))
}

pub async fn remove(engine: &Engine, params: Value) -> Outcome {
    let params: QueueIdParams = parse(params)?;
    engine
        .remove_queue(queue_id(&params.id)?)
        .await
        .map_err(app_error)?;
    Ok(Value::Null)
}

pub async fn pause(engine: &Engine, params: Value) -> Outcome {
    let params: QueueIdParams = parse(params)?;
    let queue = engine
        .pause_queue(queue_id(&params.id)?)
        .await
        .map_err(app_error)?;
    reply(&view(&queue, engine.default_queue()))
}

pub async fn resume(engine: &Engine, params: Value) -> Outcome {
    let params: QueueIdParams = parse(params)?;
    let queue = engine
        .resume_queue(queue_id(&params.id)?)
        .await
        .map_err(app_error)?;
    reply(&view(&queue, engine.default_queue()))
}

/// `job.move`.
pub async fn move_jobs(engine: &Engine, params: Value) -> Outcome {
    let params: MoveParams = parse(params)?;
    let ids = params
        .ids
        .iter()
        .map(|id| job_id(id))
        .collect::<Result<Vec<JobId>, _>>()?;
    let moved = engine
        .move_jobs(&ids, queue_id(&params.queue)?, bw_app::Placement::Bottom)
        .await
        .map_err(app_error)?;
    reply(&JobsResult {
        jobs: moved.iter().map(JobView::from).collect(),
    })
}

pub fn queue_id(text: &str) -> Result<QueueId, RpcError> {
    text.parse()
        .map_err(|_| invalid_params(format!("{text:?} is not a queue id")))
}
