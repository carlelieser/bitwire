//! `job.counts`: the numbers beside the sidebar's items.

use bw_app::Engine;
use bw_core::api::counts::CountsResult;

use crate::errors::app_error;
use crate::{Outcome, reply};

pub async fn counts(engine: &Engine) -> Outcome {
    let counts = engine.job_counts().await.map_err(app_error)?;
    reply(&CountsResult::from(&counts))
}
