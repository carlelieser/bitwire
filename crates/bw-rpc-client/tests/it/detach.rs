//! An engine a client starts is in a session and a process group of its
//! own, so the hang-up a closing terminal sends to the client's group does
//! not reach it (ARCHITECTURE §2).
#![cfg(unix)]

use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::time::{Duration, Instant};

use bw_rpc_client::start::{Launcher, Started};
use rustix::process::{Pid, Signal, getpgid, getpgrp, getsid, kill_process, kill_process_group, setpgid};
use tokio::signal::unix::{SignalKind, signal};

/// How long any one wait in these tests may take.
const DEADLINE: Duration = Duration::from_secs(5);
const SIGKILL: i32 = 9;

/// A started stand-in engine, killed by its recorded pid if a test ends
/// before it collects the engine's exit.
struct Engine {
    pid: Pid,
    started: Option<Started>,
}

impl Engine {
    fn start(dir: &Path) -> Self {
        let program = dir.join("bitwired");
        write_executable(&program, "#!/bin/sh\nexec sleep 600\n");
        let launcher = Launcher {
            program: &program,
            data: &dir.join("data"),
            config: &dir.join("config"),
        };
        let started = launcher.spawn().expect("spawn the stand-in");
        let id = i32::try_from(started.id()).expect("a pid");
        let pid = Pid::from_raw(id).expect("a running process");
        Self {
            pid,
            started: Some(started),
        }
    }

    /// Kills it by its pid and says how it ended.
    fn kill(mut self) -> ExitStatus {
        kill_process(self.pid, Signal::KILL).expect("kill the stand-in");
        let mut started = self.started.take().expect("not yet collected");
        ended(&mut started)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        if let Some(mut started) = self.started.take() {
            let _ = kill_process(self.pid, Signal::KILL);
            let _ = started.wait();
        }
    }
}

fn ended(started: &mut Started) -> ExitStatus {
    let deadline = Instant::now() + DEADLINE;
    loop {
        if let Some(status) = started.try_wait().expect("its status") {
            return status;
        }
        assert!(Instant::now() < deadline, "the stand-in did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Written by a child process, so no fork elsewhere holds it open for
/// writing when it runs (ETXTBSY).
fn write_executable(path: &Path, text: &str) {
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg("printf '%s' \"$1\" > \"$0\" && chmod 755 \"$0\"")
        .arg(path)
        .arg(text)
        .status()
        .expect("spawn sh");
    assert!(status.success(), "write {}: {status}", path.display());
}

#[test]
fn the_started_engine_leads_a_session_and_a_group_of_its_own() {
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::start(dir.path());

    let session = getsid(Some(engine.pid)).expect("its session");
    let group = getpgid(Some(engine.pid)).expect("its group");
    let (our_session, our_group) = (getsid(None).expect("ours"), getpgrp());
    let pid = engine.pid;
    drop(engine);

    assert_ne!(
        session, our_session,
        "it shares the session of the client's terminal"
    );
    assert_ne!(group, our_group, "it shares the group the terminal signals");
    assert_eq!((session, group), (pid, pid), "it leads both");
}

#[tokio::test]
async fn a_hang_up_sent_to_the_clients_group_leaves_the_engine_running() {
    setpgid(None, None).expect("a group of this test's own");
    let mut hang_ups = signal(SignalKind::hangup()).expect("catch SIGHUP");
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::start(dir.path());

    kill_process_group(getpgrp(), Signal::HUP).expect("hang up our group");
    let caught = tokio::time::timeout(DEADLINE, hang_ups.recv()).await;
    caught.expect("the hang-up reached this test").expect("a hang-up");
    let status = engine.kill();

    assert_eq!(
        status.signal(),
        Some(SIGKILL),
        "it ended before it was killed: {status}"
    );
}
