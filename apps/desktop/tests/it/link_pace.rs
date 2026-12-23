//! How long the shell waits for an engine it started and how often it
//! starts it again, in paused time (ARCHITECTURE §2), by the rule the CLI
//! follows too (`bw_rpc_client::start::Wait`).
#![cfg(unix)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bitwire_desktop::link::{self, Folders};
use bw_rpc_client::start::{Launcher, Parent};
use bw_testkit::executable::write_executable;

/// Starts a stand-in that ends with 3, as an engine does that finds
/// another holding the data folder, and returns once it has ended.
struct HeldElsewhere {
    program: PathBuf,
    launches: AtomicUsize,
}

impl link::Spawn for HeldElsewhere {
    fn spawn(&self, folders: &Folders) -> Result<link::Spawned, String> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        let launcher = Launcher {
            program: &self.program,
            data: &folders.data,
            config: &folders.config,
            parent: Parent::App,
        };
        let mut started = launcher.spawn().expect("spawn the stand-in");
        started.wait().expect("the stand-in ends");
        Ok(link::Spawned::new(started))
    }
}

// Each try follows the engine before it connects, as the CLI's does, so
// each end is seen at the poll after the start, then the pause is 5 polls:
// a start every 6 polls, as the CLI's test finds.
#[tokio::test(start_paused = true)]
async fn an_engine_held_elsewhere_is_started_again_after_each_pause_for_30_s() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("engine.sh");
    write_executable(&program, "#!/bin/sh\nexit 3\n");
    let held = HeldElsewhere {
        program,
        launches: AtomicUsize::new(0),
    };
    let data_dir = dir.path().join("data");
    let folders = Folders::in_data(data_dir.clone());
    let installed = link::Installed {
        folders: &folders,
        engine: &held,
        pace: link::Pace::default(),
    };
    let began = tokio::time::Instant::now();

    let error = link::open_through(&installed, &data_dir)
        .await
        .map(|_| ())
        .expect_err("never listens");

    assert_eq!(began.elapsed(), Duration::from_secs(30));
    assert_eq!(held.launches.load(Ordering::SeqCst), 1 + 300 / 6);
    assert_eq!(error.cause, "The engine didn't start listening in time.");
}
