//! The shell's engine link against a real engine in a temporary data folder.

use std::path::Path;
use std::sync::Arc;

use bitwire_desktop::link::{self, Folders};
use bw_core::paths;
use bw_engine::{Engine, EngineConfig, NoPolicy};

#[tokio::test(flavor = "multi_thread")]
async fn connects_to_a_running_engine_without_starting_another() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");

    let (_client, info) = link::open(&Folders::in_data(data_dir.clone()), Path::new("no-such-engine"))
        .await
        .expect("connect");

    assert_eq!(info.api_version, 1);
    assert!(!info.engine.is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_hello_gives_the_engines_reason_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    std::fs::write(paths::token(&data_dir), "not-the-token").expect("write a wrong token");

    let error = link::open(&Folders::in_data(data_dir), Path::new("no-such-engine"))
        .await
        .map(|(_, info)| info)
        .expect_err("a wrong token is refused");

    assert_eq!(error.cause, "The engine refused the connection: invalid token.");
    engine.shutdown().await;
}

#[tokio::test]
async fn says_why_when_the_engine_cannot_be_started() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = link::open(
        &Folders::in_data(dir.path().join("data")),
        Path::new("no-such-engine"),
    )
    .await
    .map(|(_, info)| info)
    .expect_err("nothing to start");

    assert!(
        error
            .cause
            .starts_with("Bitwire can't start the engine at no-such-engine"),
        "{error}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn says_why_when_the_engine_exits_while_starting() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = link::open(&Folders::in_data(dir.path().join("data")), Path::new("false"))
        .await
        .map(|(_, info)| info)
        .expect_err("engine exits");

    assert!(
        error.cause.starts_with("The engine stopped while starting"),
        "{error}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_event_connection_receives_job_events() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut config = EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy));
    config.download_dir = dir.path().join("downloads");
    let engine = Engine::start(config).await.expect("engine");
    let (mut client, _) = link::open(&Folders::in_data(data_dir.clone()), Path::new("no-such-engine"))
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

    let first = received.recv().await;
    assert_eq!(first.as_deref(), Some("job.added"));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_returns_once_the_engine_no_longer_listens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    let running = tokio::spawn(async move {
        engine.stop_requested().await;
        engine.shutdown().await;
    });

    link::stop(&data_dir).await.expect("stop");

    running.await.expect("the engine was asked to stop");
    let gone = link::open(&Folders::in_data(data_dir.clone()), Path::new("no-such-engine")).await;
    assert!(gone.is_err(), "the engine still listens");
    link::stop(&data_dir).await.expect("nothing left to stop");
}

/// Stands in for an engine that finds the data folder taken once.
#[cfg(unix)]
#[tokio::test]
async fn an_engine_that_found_the_folder_taken_is_tried_again() {
    let dir = tempfile::tempdir().expect("temp dir");
    let script = dir.path().join("engine.sh");
    let tried = dir.path().join("tried");
    let text = format!(
        "#!/bin/sh\nif [ -e '{0}' ]; then exit 7; fi\ntouch '{0}'\nexit 3\n",
        tried.display()
    );
    write_executable(&script, &text);

    let error = link::open(&Folders::in_data(dir.path().join("data")), &script)
        .await
        .map(|(_, info)| info)
        .expect_err("the second try stops with another status");

    assert!(error.cause.contains("exit status: 7"), "{error}");
}

/// Writes an executable from a child process. A file this process writes
/// can be held open for writing by a child another test forks at that
/// moment, and running it then fails with ETXTBSY.
#[cfg(unix)]
fn write_executable(path: &Path, text: &str) {
    let status = std::process::Command::new("sh")
        .args(["-c", "printf '%s' \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .arg(text)
        .status()
        .expect("spawn sh");
    assert!(status.success(), "writing {} failed: {status}", path.display());
}
