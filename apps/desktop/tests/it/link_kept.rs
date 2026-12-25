//! The engine process the shell keeps as a connection opens: an engine
//! that ended is collected, and one still running is kept and never ended
//! (#443).
#![cfg(unix)]

use std::path::Path;
use std::time::{Duration, Instant};

use bitwire_desktop::link::{self, Process};
use bw_rpc_client::start::Launcher;
use bw_testkit::executable::write_executable;

/// How long any one wait in these tests may take.
const DEADLINE: Duration = Duration::from_secs(5);
const ENDS: &str = "#!/bin/sh\nexit 0\n";
const RUNS: &str = "#!/bin/sh\nexec sleep 600\n";

/// A stand-in engine, killed by its pid when the test ends.
struct StandIn {
    pid: u32,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        drop(
            std::process::Command::new("kill")
                .args(["-9", &self.pid.to_string()])
                .status(),
        );
    }
}

fn start(dir: &Path, name: &str, script: &str) -> (Box<dyn Process>, StandIn) {
    let program = dir.join(name);
    write_executable(&program, script);
    let launcher = Launcher {
        program: &program,
        data: &dir.join("data"),
        config: &dir.join("config"),
    };
    let started = launcher.spawn().expect("spawn the stand-in");
    let pid = started.id();
    (Box::new(started), StandIn { pid })
}

/// The process's `ps` state, such as `Z` for one ended and not collected;
/// `None` once it is gone.
fn state(pid: u32) -> Option<String> {
    let listed = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("run ps");
    let state = String::from_utf8_lossy(&listed.stdout).trim().to_owned();
    (!state.is_empty()).then_some(state)
}

fn is_uncollected(state: Option<&String>) -> bool {
    state.is_some_and(|state| state.starts_with('Z'))
}

/// Waits until the stand-in has ended, failing after [`DEADLINE`].
fn ended(stand_in: &StandIn) {
    let deadline = Instant::now() + DEADLINE;
    while !is_uncollected(state(stand_in.pid).as_ref()) {
        assert!(Instant::now() < deadline, "the stand-in never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn an_engine_that_ended_is_collected_when_another_is_started() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (old, gone) = start(dir.path(), "old", ENDS);
    let (new, running) = start(dir.path(), "new", RUNS);
    ended(&gone);

    let kept = link::kept(Some(old), Some(new));

    assert_eq!(state(gone.pid), None, "the ended engine was not collected");
    assert_eq!(kept.map(|kept| kept.id()), Some(running.pid));
}

#[test]
fn an_engine_that_ended_is_collected_when_another_already_runs() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (old, gone) = start(dir.path(), "old", ENDS);
    ended(&gone);

    let kept = link::kept(Some(old), None);

    assert_eq!(state(gone.pid), None, "the ended engine was not collected");
    assert!(kept.is_none(), "an ended engine is kept");
}

#[test]
fn an_engine_still_running_is_kept_and_never_ended() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (old, running) = start(dir.path(), "old", RUNS);

    let kept = link::kept(Some(old), None);
    let now = state(running.pid);

    assert_eq!(kept.map(|kept| kept.id()), Some(running.pid));
    assert!(
        now.is_some() && !is_uncollected(now.as_ref()),
        "it was ended: {now:?}"
    );
}
