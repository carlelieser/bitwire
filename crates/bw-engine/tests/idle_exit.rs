//! Idle exit through the composition root (ARCHITECTURE §2): an engine that
//! stopped itself holds its data folder until its owner shuts it down.
//!
//! Time is paused, so the 10-minute grace passes once every task waits.
//! The store's reads run on the blocking pool, which holds paused time
//! still while they run, so the grace cannot pass during one.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bw_engine::{Engine, EngineConfig, NoPolicy, StartError};
use tokio::time::timeout;

/// Longer than the grace, on paused time.
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

fn config(data_dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_data_dir(data_dir.to_owned()).with_policy(Arc::new(NoPolicy));
    config.download_dir = data_dir.join("downloads");
    config
}

#[tokio::test(start_paused = true)]
async fn after_an_idle_exit_shutdown_frees_the_folder_for_the_next_engine() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(config(&data_dir)).await.expect("engine");

    let asked = timeout(PATIENCE, engine.stop_requested()).await;
    asked.expect("the idle engine asked to stop");
    let held = Engine::start(config(&data_dir)).await.map(drop);
    assert!(
        matches!(held, Err(StartError::AlreadyRunning(_))),
        "the folder was free before shutdown: {held:?}"
    );
    engine.shutdown().await;

    let next = Engine::start(config(&data_dir)).await;
    next.expect("the next engine starts on the folder")
        .shutdown()
        .await;
}
