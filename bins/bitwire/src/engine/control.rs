//! `engine start`, `engine stop`, and `engine restart`.

use std::path::Path;
use std::time::Duration;

use bw_core::paths;
use serde_json::json;

use crate::cli::GlobalArgs;
use crate::connect::{Connect, LocalEngine};
use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;

use super::engine_absent;

/// How long `engine restart` waits for the engine it stopped to be gone, and
/// how often it looks.
const GONE_WITHIN: Duration = Duration::from_secs(10);
const GONE_POLL: Duration = Duration::from_millis(250);

pub async fn start(connector: &impl Connect) -> Result<Printed, Failure> {
    connector.connect().await?;
    Ok("Started.".to_owned().into())
}

pub async fn stop(global: &GlobalArgs) -> Result<Printed, Failure> {
    let engine = LocalEngine::new(global).never_spawning();
    let mut session = engine.connect().await.map_err(engine_absent)?;
    session.call("engine.shutdown", json!({})).await?;
    Ok("Stopped.".to_owned().into())
}

/// Stops the engine if one is running and waits for it to be gone, then starts
/// a fresh one. An engine that does not go away is left to the person, for the
/// CLI has no hold on a process it did not start.
pub async fn restart(global: &GlobalArgs, connector: &impl Connect) -> Result<Printed, Failure> {
    let still = LocalEngine::new(global).never_spawning();
    let data = still.data_folder()?;
    if let Ok(mut session) = still.connect().await {
        let _ = session.call("engine.shutdown", json!({})).await;
        drop(session);
        wait_gone(&data).await?;
    }
    connector.connect().await?;
    Ok("Restarted.".to_owned().into())
}

/// Waits for the stopped engine to remove its endpoint record, so the fresh
/// start does not meet the data folder still held by the engine on its way
/// out. A clean stop removes it; one that lingers is [`stuck`].
async fn wait_gone(data: &Path) -> Result<(), Failure> {
    let record = data.join(paths::ENDPOINT_RECORD);
    let within = tokio::time::Instant::now() + GONE_WITHIN;
    loop {
        if !record.exists() {
            return Ok(());
        }
        if tokio::time::Instant::now() >= within {
            return Err(stuck());
        }
        tokio::time::sleep(GONE_POLL).await;
    }
}

fn stuck() -> Failure {
    Failure::new(exit::FAILURE, "Bitwire engine didn't stop.")
        .hint("it may be stuck; end its process and try again.")
}
