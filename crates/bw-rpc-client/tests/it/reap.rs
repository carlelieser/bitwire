//! An engine a client leaves is collected once it ends, and never ended by
//! the client (#443).
#![cfg(unix)]

use std::path::Path;

use bw_rpc_client::start::{Launcher, Started};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process, waitid};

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

fn process(pid: u32) -> Pid {
    Pid::from_raw(i32::try_from(pid).expect("a pid")).expect("a process")
}

/// Blocks until `pid` has ended, leaving its exit to be collected.
fn ended(pid: u32) {
    let exited = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
    waitid(WaitId::Pid(process(pid)), exited).expect("wait for the stand-in to end");
}

fn kill(pid: u32) {
    kill_process(process(pid), Signal::KILL).expect("kill the stand-in");
}

#[test]
fn an_engine_that_ended_is_collected_when_left() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (started, pid) = start(dir.path(), "#!/bin/sh\nexit 0\n");
    ended(pid);

    started.reap();

    assert_eq!(state(pid), None, "the ended engine was not collected");
}

#[test]
fn an_engine_left_running_runs_on_and_is_collected_once_it_ends() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut started, pid) = start(dir.path(), "#!/bin/sh\nexec sleep 600\n");
    let collected = started.collected();

    started.reap();
    let running = state(pid);
    kill(pid);

    assert!(
        running.is_some() && !is_uncollected(running.clone()),
        "it was ended: {running:?}"
    );
    collected.recv().expect("the reaper collected it");
    assert_eq!(state(pid), None, "it ended and was not collected");
}
