//! An engine a client leaves is collected once it ends, and never ended by
//! the client (#443).
#![cfg(unix)]

use std::path::Path;
use std::time::{Duration, Instant};

use bw_rpc_client::start::{Launcher, Started};
use rustix::process::{Pid, Signal, kill_process};

/// How long any one wait in these tests may take.
const DEADLINE: Duration = Duration::from_secs(5);

fn start(dir: &Path, script: &str) -> (Started, u32) {
    let program = dir.join("bitwired");
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg("printf '%s' \"$1\" > \"$0\" && chmod 755 \"$0\"")
        .arg(&program)
        .arg(script)
        .status()
        .expect("spawn sh");
    assert!(status.success(), "write {}: {status}", program.display());
    let launcher = Launcher {
        program: &program,
        data: &dir.join("data"),
        config: &dir.join("config"),
    };
    let started = launcher.spawn().expect("spawn the stand-in");
    let pid = started.id();
    (started, pid)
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

fn is_uncollected(state: Option<String>) -> bool {
    state.is_some_and(|state| state.starts_with('Z'))
}

/// Waits until `pid` is in a state `is_in` accepts, failing after [`DEADLINE`].
fn until(pid: u32, is_in: impl Fn(Option<String>) -> bool, what: &str) {
    let deadline = Instant::now() + DEADLINE;
    while !is_in(state(pid)) {
        assert!(Instant::now() < deadline, "process {pid}: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn kill(pid: u32) {
    let pid = Pid::from_raw(i32::try_from(pid).expect("a pid")).expect("a process");
    kill_process(pid, Signal::KILL).expect("kill the stand-in");
}

#[test]
fn an_engine_that_ended_is_collected_when_left() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (started, pid) = start(dir.path(), "#!/bin/sh\nexit 0\n");
    until(pid, is_uncollected, "it never ended");

    started.reap();

    assert_eq!(state(pid), None, "the ended engine was not collected");
}

#[test]
fn an_engine_left_running_runs_on_and_is_collected_once_it_ends() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (started, pid) = start(dir.path(), "#!/bin/sh\nexec sleep 600\n");

    started.reap();
    let running = state(pid);
    kill(pid);

    assert!(
        running.is_some() && !is_uncollected(running.clone()),
        "it was ended: {running:?}"
    );
    until(pid, |state| state.is_none(), "it ended and was not collected");
}
