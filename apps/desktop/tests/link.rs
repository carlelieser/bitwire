//! The shell's engine link against a real engine in a temporary data folder.

use std::path::Path;

use bitwire_desktop::link;
use bw_engine::{Engine, EngineConfig};

#[tokio::test(flavor = "multi_thread")]
async fn connects_to_a_running_engine_without_starting_another() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()))
        .await
        .expect("engine");

    let (_client, info) = link::open(&data_dir, Path::new("no-such-engine"))
        .await
        .expect("connect");

    assert_eq!(info.api_version, 1);
    assert!(!info.engine.is_empty());
    engine.shutdown().await;
}

#[tokio::test]
async fn says_why_when_the_engine_cannot_be_started() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = link::open(&dir.path().join("data"), Path::new("no-such-engine"))
        .await
        .map(|(_, info)| info)
        .expect_err("nothing to start");

    assert!(
        error.starts_with("Bitwire can't start the engine at no-such-engine"),
        "{error}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn says_why_when_the_engine_exits_while_starting() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = link::open(&dir.path().join("data"), Path::new("false"))
        .await
        .map(|(_, info)| info)
        .expect_err("engine exits");

    assert!(error.starts_with("The engine stopped while starting"), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_event_connection_receives_job_events() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut config = EngineConfig::for_data_dir(data_dir.clone());
    config.download_dir = dir.path().join("downloads");
    let engine = Engine::start(config).await.expect("engine");
    let (mut client, _) = link::open(&data_dir, Path::new("no-such-engine"))
        .await
        .expect("connect");
    let events = link::open_events(&data_dir).await.expect("events");
    let (sender, mut received) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(link::forward(events, move |notification| {
        drop(sender.send(notification.method))
    }));

    let unreachable = "http://127.0.0.1:9/file.bin";
    client
        .call("job.add", serde_json::json!({ "inputs": [unreachable] }))
        .await
        .expect("job.add");

    let first = tokio::time::timeout(std::time::Duration::from_secs(5), received.recv())
        .await
        .expect("an event in time");
    assert_eq!(first.as_deref(), Some("job.added"));
    engine.shutdown().await;
}
