//! Fail closed (NFR-S3, ARCHITECTURE §9.1): an engine that cannot make its
//! data folder, token or endpoint record owner-only does not start, and
//! leaves nothing after the step that failed.

use std::path::Path;
use std::sync::Arc;

use bw_core::paths;
use bw_engine::{Engine, EngineConfig, NoPolicy, StartError};

fn config(data_dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_data_dir(data_dir.to_owned()).with_policy(Arc::new(NoPolicy));
    config.download_dir = data_dir.join("downloads");
    config
}

/// The path of the step that failed, or why the start was not that.
fn failed_step(started: Result<Engine, StartError>) -> Result<(&'static str, std::path::PathBuf), String> {
    match started {
        Err(StartError::Io { action, path, .. }) => Ok((action, path)),
        Err(other) => Err(format!("refused for another reason: {other}")),
        Ok(_) => Err("started".to_owned()),
    }
}

#[tokio::test]
async fn a_data_folder_that_cannot_be_made_stops_the_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::write(&data_dir, "").expect("a file where the folder goes");

    let failed = failed_step(Engine::start(config(&data_dir)).await);

    assert_eq!(failed, Ok(("create", data_dir)));
}

#[tokio::test]
async fn a_token_that_cannot_be_made_stops_the_start_before_it_listens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::create_dir_all(paths::token(&data_dir)).expect("a folder where the token goes");

    let failed = failed_step(Engine::start(config(&data_dir)).await);

    assert_eq!(failed, Ok(("write", paths::token(&data_dir))));
    assert!(
        !paths::endpoint_record(&data_dir).exists(),
        "an endpoint was recorded"
    );
}

#[tokio::test]
async fn an_endpoint_record_that_cannot_be_made_stops_the_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let record = paths::endpoint_record(&data_dir);
    std::fs::create_dir_all(&record).expect("a folder where the record goes");

    let failed = failed_step(Engine::start(config(&data_dir)).await);

    assert_eq!(failed, Ok(("write", record)));
}
