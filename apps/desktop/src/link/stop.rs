//! Stopping the engine: asked first, then made to.

use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

use bw_core::paths::Endpoint;
use bw_rpc_client::Client;

use super::{POLL, endpoint, hello};

/// How long an engine asked to stop may take to save its work; one this shell
/// started is killed after that.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// Stops the engine for `data_dir`, if one listens, and waits until it no
/// longer does.
pub async fn stop(data_dir: &Path) -> Result<(), String> {
    stop_owned(data_dir, None, STOP_TIMEOUT).await
}

/// As [`stop`]. An engine process this shell started that is still running
/// after `grace` is killed, listening or not.
pub async fn stop_owned(data_dir: &Path, process: Option<&mut Child>, grace: Duration) -> Result<(), String> {
    let endpoint = endpoint(data_dir);
    let asked = ask_to_stop(data_dir, &endpoint).await;
    let Some(process) = process else {
        asked?;
        return wait_until_unreachable(&endpoint, grace).await;
    };
    // A refusal or silence is what a stuck engine does; the kill answers it.
    wait_or_kill(process, grace).await?;
    wait_until_unreachable(&endpoint, grace).await
}

async fn ask_to_stop(data_dir: &Path, endpoint: &Endpoint) -> Result<(), String> {
    let Ok(client) = Client::connect(endpoint).await else {
        return Ok(());
    };
    let (mut client, _) = hello(data_dir, client).await?;
    client
        .engine_shutdown()
        .await
        .map_err(|error| format!("The engine refused to stop: {error}."))
}

async fn wait_until_unreachable(endpoint: &Endpoint, grace: Duration) -> Result<(), String> {
    let deadline = Instant::now() + grace;
    while Client::connect(endpoint).await.is_ok() {
        if Instant::now() > deadline {
            return Err("The engine didn't stop in time.".into());
        }
        tokio::time::sleep(POLL).await;
    }
    Ok(())
}

async fn wait_or_kill(process: &mut Child, grace: Duration) -> Result<(), String> {
    let lost = |error: std::io::Error| format!("Bitwire lost track of the engine: {error}.");
    let deadline = Instant::now() + grace;
    while Instant::now() <= deadline {
        if process.try_wait().map_err(lost)?.is_some() {
            return Ok(());
        }
        tokio::time::sleep(POLL).await;
    }
    process.kill().map_err(lost)?;
    process.wait().map(drop).map_err(lost)
}
