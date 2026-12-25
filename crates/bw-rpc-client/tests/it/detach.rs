//! An engine a client starts is in a session and a process group of its
//! own, so the hang-up a closing terminal sends to the client's group does
//! not reach it (ARCHITECTURE §2).
#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::ExitStatus;
use std::time::Duration;

use bw_rpc_client::start::{Launcher, Started};
use rustix::process::{Pid, Signal, getpgid, getpgrp, getsid, kill_process, kill_process_group};
use tokio::signal::unix::{SignalKind, signal};

/// How long the test waits for its own hang-up to reach it.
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
        started.wait().expect("how the stand-in ended")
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

/// Names the environment variable that makes `client` act as the client.
const CLIENT_DIR: &str = "BW_DETACH_CLIENT_DIR";

/// The client the hang-up test starts as a child process in a group of its
/// own: it starts the stand-in engine, tells the test it is ready, waits
/// for the hang-up, then kills the engine and says how it ended. Without
/// the variable set it is not a test and passes at once.
#[tokio::test]
async fn client() {
    let Some(dir) = std::env::var_os(CLIENT_DIR) else {
        return;
    };
    let mut hang_ups = signal(SignalKind::hangup()).expect("catch SIGHUP");
    let engine = Engine::start(Path::new(&dir));
    println!("{READY}");

    let caught = tokio::time::timeout(DEADLINE, hang_ups.recv()).await; // test-time: hang-guard (a real SIGHUP)
    caught
        .expect("the hang-up reached the client")
        .expect("a hang-up");
    let status = engine.kill();
    println!("{ENDED}{}", status.signal().unwrap_or(0));
}

const READY: &str = "client-ready";
const ENDED: &str = "engine-ended-by-signal:";

#[test]
fn a_hang_up_sent_to_the_clients_group_leaves_the_engine_running() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut client = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", "detach::client", "--nocapture"])
        .env(CLIENT_DIR, dir.path())
        .stdout(std::process::Stdio::piped())
        .process_group(0)
        .spawn()
        .expect("start the client in a group of its own");
    let pid = Pid::from_raw(i32::try_from(client.id()).expect("a pid")).expect("a running process");
    assert_eq!(
        getpgid(Some(pid)).expect("its group"),
        pid,
        "it leads a group of its own"
    );
    let mut lines = BufReader::new(client.stdout.take().expect("piped")).lines();
    let ready = lines.by_ref().map_while(Result::ok).any(|line| line == READY);
    assert!(ready, "the client ended before it was ready");

    kill_process_group(pid, Signal::HUP).expect("hang up the client's group");
    let ended = lines
        .by_ref()
        .map_while(Result::ok)
        .find_map(|line| line.strip_prefix(ENDED).map(str::to_owned));
    lines.for_each(drop); // read to its end, so it never writes to a closed pipe
    let client_status = client.wait().expect("the client ended");

    assert!(client_status.success(), "the client failed: {client_status}");
    assert_eq!(
        ended.as_deref(),
        Some(SIGKILL.to_string().as_str()),
        "the engine ended before it was killed (signal in the line)"
    );
}
