//! How the shell's engine link starts an engine for a data folder and
//! waits for it to listen (ARCHITECTURE §2, §8.2), with stand-ins for the
//! engine binary.
#![cfg(unix)]

use std::path::PathBuf;
use std::sync::Arc;

use bitwire_desktop::link::{self, Folders};
use bw_core::location::{Surroundings, locate};
use bw_core::paths::{self, Endpoint};
use bw_engine::{Engine, EngineConfig, NoPolicy};
use bw_rpc_client::start::{Launcher, Parent};
use bw_testkit::executable::write_executable;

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

/// Starts a stand-in engine that runs until killed, having rewritten the
/// endpoint record to `listening` before it returns, as an engine that
/// listens elsewhere does once it starts.
struct Relisting {
    listening: Endpoint,
    program: PathBuf,
}

impl link::Spawn for Relisting {
    fn spawn(&self, folders: &Folders) -> Result<link::Spawned, String> {
        let record = self.listening.record().expect("a record");
        std::fs::write(paths::endpoint_record(&folders.data), record).expect("write record");
        let launcher = Launcher {
            program: &self.program,
            data: &folders.data,
            config: &folders.config,
            parent: Parent::App,
        };
        Ok(link::Spawned::new(launcher.spawn().expect("spawn the stand-in")))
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
    let surroundings = Surroundings {
        listening: Some(Endpoint::Socket(dir.path().join("run.sock"))),
        ..Surroundings::default()
    };
    let location = locate(&surroundings, Some(&data_dir)).expect("a location");
    let config = EngineConfig::at(location).with_policy(Arc::new(NoPolicy));
    let engine = Engine::start(config).await.expect("engine");
    let stale = Endpoint::Socket(data_dir.join("stale.sock"))
        .record()
        .expect("a record");
    std::fs::write(paths::endpoint_record(&data_dir), stale).expect("write a stale record");
    let folders = Folders::in_data(data_dir.clone());
    let program = dir.path().join("engine.sh");
    write_executable(&program, "#!/bin/sh\nexec sleep 600\n");
    let relisting = Relisting {
        listening: engine.endpoint().clone(),
        program,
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
    engine.shutdown().await;
}

/// The engine works in the root folder, never the shell's, and the shell
/// makes no folder: only the engine makes the data folder (ARCHITECTURE
/// §9.1), which this stand-in never does.
#[tokio::test]
async fn the_engine_works_in_the_root_folder_and_the_shell_makes_no_folder() {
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
    assert_eq!(worked_in.trim_end(), "/");
    assert!(!data_dir.exists(), "the shell made the data folder");
}
