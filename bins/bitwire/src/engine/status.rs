//! `engine status`: the engine's version, uptime, data folder, and clients.

use std::path::Path;

use bw_core::api::engine::EngineStatus;
use serde_json::json;

use crate::cli::GlobalArgs;
use crate::connect::{Connect, LocalEngine};
use crate::console::{Console, Printed};
use crate::failure::Failure;
use crate::home::Home;
use crate::units;

use super::engine_absent;

pub async fn run(global: &GlobalArgs, is_json: bool, console: &mut Console<'_>) -> Result<Printed, Failure> {
    let engine = LocalEngine::new(global).never_spawning();
    let data = engine.data_folder()?;
    let mut session = engine.connect().await.map_err(engine_absent)?;
    let status: EngineStatus = session.call_as("engine.status", json!({})).await?;
    if is_json {
        let document = serde_json::to_value(&status).expect("a status is plain JSON");
        return Ok(document.to_string().into());
    }
    Ok(block(&status, &data, &console.home()).into())
}

fn block(status: &EngineStatus, data: &Path, home: &Home) -> String {
    let folder = home.shown(&data.to_string_lossy());
    // The labels are padded to 8, the longest plus a space, so values align.
    let row = |label: &str, value: String| format!("{label:<8}{value}");
    [
        row("Version", status.version.clone()),
        row("Uptime", units::elapsed(status.uptime_seconds)),
        row("Data", folder),
        row("Clients", status.clients.to_string()),
    ]
    .join("\n")
}
