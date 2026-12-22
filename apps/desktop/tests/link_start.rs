//! How the shell's engine link starts an engine for a data folder and
//! waits for it to listen (ARCHITECTURE §2, §8.2), with stand-ins for the
//! engine binary.
#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;

use bitwire_desktop::link::{self, Folders};
use bw_core::paths::{self, Endpoint};
use bw_engine::{Engine, EngineConfig, NoPolicy};

/// Stands in for an engine that finds the data folder taken once.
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
fn write_executable(path: &Path, text: &str) {
    let status = std::process::Command::new("sh")
        .args(["-c", "printf '%s' \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .arg(text)
        .status()
        .expect("spawn sh");
    assert!(status.success(), "writing {} failed: {status}", path.display());
}

/// Starts a stand-in engine that runs until killed, having rewritten the
/// endpoint record to `listening` before it returns, as an engine that
/// listens elsewhere does once it starts.
struct Relisting {
    listening: Endpoint,
}

impl link::Spawn for Relisting {
    fn spawn(&self, folders: &Folders) -> Result<link::Spawned, String> {
        let record = self.listening.record().expect("a record");
        std::fs::write(paths::endpoint_record(&folders.data), record).expect("write record");
        let child = std::process::Command::new("sleep")
            .arg("600")
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawn sleep");
        Ok(link::Spawned::new(child))
    }
}

// The record names a socket nothing listens on, as one left by an engine
// started from ssh does, and the engine listens elsewhere; the stand-in
// rewrites the record before its spawn returns, so the first try after it
// can find the engine whatever the timing.
#[tokio::test(flavor = "multi_thread")]
async fn a_stale_record_is_read_again_while_the_started_engine_comes_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut config = EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy));
    config.endpoint = Endpoint::Socket(dir.path().join("run.sock"));
    let engine = Engine::start(config).await.expect("engine");
    let stale = Endpoint::Socket(data_dir.join("stale.sock"))
        .record()
        .expect("a record");
    std::fs::write(paths::endpoint_record(&data_dir), stale).expect("write a stale record");
    let folders = Folders::in_data(data_dir.clone());
    let relisting = Relisting {
        listening: engine.endpoint().clone(),
    };
    let pace = link::Pace {
        poll: std::time::Duration::ZERO,
        attempts: 3,
        restart: std::time::Duration::ZERO,
    };
    let installed = link::Installed {
        folders: &folders,
        engine: &relisting,
        pace,
    };

    let opened = link::open_through(&installed, &data_dir).await;

    let (_client, info, process) = opened.expect("connected to the engine where it now listens");
    assert_eq!(info.api_version, 1);
    let mut process = process.expect("the stand-in still runs");
    process.kill().expect("kill the stand-in");
    process.wait().expect("reap the stand-in");
    engine.shutdown().await;
}

#[tokio::test]
async fn the_engine_works_in_its_data_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let script = dir.path().join("engine.sh");
    let worked_in = dir.path().join("worked-in");
    write_executable(
        &script,
        &format!("#!/bin/sh\npwd -P > '{}'\n", worked_in.display()),
    );
    let data_dir = dir.path().join("data");

    let stopped = link::open(&Folders::in_data(data_dir.clone()), &script).await;

    assert!(stopped.is_err(), "the stand-in never listens");
    let worked_in = std::fs::read_to_string(&worked_in).expect("the stand-in ran");
    let data_dir = data_dir.canonicalize().expect("the data folder exists");
    assert_eq!(worked_in.trim_end(), data_dir.display().to_string());
}
