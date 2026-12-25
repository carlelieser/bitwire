//! `engine.diagnostics`, answered from the engine with the versions the
//! server was given.

use crate::errors::app_error;
use crate::{Outcome, ServerConfig, reply};

pub async fn report(config: &ServerConfig) -> Outcome {
    let version = config.engine_version.clone();
    let report = config.engine.diagnostics(version, config.schema_version).await;
    reply(&report.map_err(app_error)?)
}
