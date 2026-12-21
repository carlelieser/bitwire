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

#[tokio::test(flavor = "multi_thread")]
async fn stop_returns_once_the_engine_no_longer_listens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()))
        .await
        .expect("engine");
    let running = tokio::spawn(async move {
        engine.stop_requested().await;
        engine.shutdown().await;
    });

    link::stop(&data_dir).await.expect("stop");

    running.await.expect("the engine was asked to stop");
    let gone = link::open(&data_dir, Path::new("no-such-engine")).await;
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

    let error = link::open(&dir.path().join("data"), &script)
        .await
        .map(|(_, info)| info)
        .expect_err("the second try stops with another status");

    assert!(error.contains("exit status: 7"), "{error}");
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

/// Stands in for an engine process.
#[cfg(unix)]
fn spawn_script(script: &str) -> std::process::Child {
    std::process::Command::new("sh")
        .args(["-c", script])
        .spawn()
        .expect("spawn")
}

#[cfg(unix)]
#[tokio::test]
async fn an_engine_that_ignores_the_request_to_stop_is_killed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut engine = spawn_script("exec sleep 60");

    let grace = std::time::Duration::from_millis(300);
    let stopped = link::stop_owned(&dir.path().join("data"), Some(&mut engine), grace).await;

    stopped.expect("stop");
    let status = engine.try_wait().expect("status").expect("the engine is gone");
    assert!(!status.success(), "{status}");
}

#[cfg(unix)]
#[tokio::test]
async fn an_engine_that_stops_within_the_grace_period_is_left_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut engine = spawn_script("sleep 0.5");

    let grace = std::time::Duration::from_secs(10);
    link::stop_owned(&dir.path().join("data"), Some(&mut engine), grace)
        .await
        .expect("stop");

    let status = engine.try_wait().expect("status").expect("the engine is gone");
    assert!(status.success(), "{status}");
}
