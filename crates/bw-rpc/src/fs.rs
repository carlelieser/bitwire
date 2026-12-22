//! `fs.*`, answered from the engine.

use std::path::PathBuf;

use bw_core::api::fs::{FreeSpaceParams, FreeSpaceResult};
use serde_json::Value;

use bw_app::Engine;

use crate::errors::app_error;
use crate::queues::queue_id;
use crate::{Outcome, parse, reply};

pub async fn free_space(engine: &Engine, params: Value) -> Outcome {
    let params: FreeSpaceParams = parse(params)?;
    let queue = params.queue.as_deref().map(queue_id).transpose()?;
    let space = engine
        .free_space(params.directory.map(PathBuf::from), queue)
        .await
        .map_err(app_error)?;
    reply(&FreeSpaceResult {
        volume: space.volume,
        free_bytes: space.available_bytes,
    })
}
