//! The engine and the bench server as processes a run starts: waiting for
//! the engine to listen, never leaving a child behind, and reading what the
//! server counted. The engine here is a shell script that plays one.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use xtask::measure::engine::{Engine, Launch, listening};
use xtask::measure::server::{Served, parse_counts};

const SOON: Duration = Duration::from_millis(1);
const PLENTY: Duration = Duration::from_secs(30);

#[test]
fn the_engine_is_up_once_it_says_it_listens() {
    let (ours, mut engine) = UnixStream::pair().expect("a socket pair");
    engine
        .write_all(b"starting up\nbitwired: listening on /tmp/bw/rpc.sock\nlater lines\n")
        .expect("write");

    assert_eq!(listening(ours, PLENTY), Ok(()));
}

#[test]
fn an_engine_that_says_nothing_times_out() {
    let (ours, _engine) = UnixStream::pair().expect("a socket pair");

    let failed = listening(ours, SOON).expect_err("times out");

    assert!(failed.contains("did not listen within 1 ms"), "{failed}");
}

#[test]
fn an_engine_that_ends_first_is_reported_with_what_it_said() {
    let (ours, mut engine) = UnixStream::pair().expect("a socket pair");
    engine.write_all(b"cannot bind\n").expect("write");
    drop(engine);

    let failed = listening(ours, PLENTY).expect_err("ends");

    assert!(
        failed.contains("ended before it listened: cannot bind"),
        "{failed}"
    );
}

/// An executable that behaves as `body` says, in `folder`. It is run with
/// `--data-dir <folder>/data ...`, so `$2` is the data folder.
fn script(folder: &Path, body: &str) -> PathBuf {
    let path = folder.join("fake-bitwired");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write the script");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("make it executable");
    path
}

fn is_running(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("run kill")
        .success()
}

/// The process the script recorded in `<folder>/data/pid`.
fn recorded_pid(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("data/pid"))
        .expect("the script ran")
        .trim()
        .to_owned()
}

const LISTEN: &str = r#"echo $$ > "$2/pid"; echo "socket /x.sock" > "$2/rpc.endpoint"; echo "bitwired: listening on /x.sock" >&2"#;

#[test]
fn a_running_engine_is_ended_when_it_is_dropped() {
    let folder = tempfile::tempdir().expect("temp dir");
    let body = format!("{LISTEN}; echo secret > \"$2/rpc.token\"; exec sleep 1000");
    let binary = script(folder.path(), &body);

    let engine = Engine::start(&binary, folder.path(), &[]).expect("starts");

    assert_eq!(engine.token, "secret");
    let pid = recorded_pid(folder.path());
    assert!(is_running(&pid));
    drop(engine);
    assert!(!is_running(&pid));
}

#[test]
fn the_socket_is_the_one_the_endpoint_record_names_whatever_the_line_says() {
    let folder = tempfile::tempdir().expect("temp dir");
    let socket = folder.path().join("elsewhere.sock");
    let body = format!(
        "echo secret > \"$2/rpc.token\"; printf 'socket {}' > \"$2/rpc.endpoint\"; \
         echo 'bitwired: listening on the endpoint rpc.endpoint in the data folder records' >&2; \
         exec sleep 1000",
        socket.display()
    );
    let binary = script(folder.path(), &body);

    let engine = Engine::start(&binary, folder.path(), &[]).expect("starts");

    assert_eq!(engine.socket, socket);
}

#[test]
fn an_engine_whose_start_fails_after_it_spawned_is_ended() {
    let folder = tempfile::tempdir().expect("temp dir");
    // It listens but writes no token, so the start fails reading it.
    let binary = script(folder.path(), &format!("{LISTEN}; exec sleep 1000"));

    let failed = Engine::start(&binary, folder.path(), &[])
        .err()
        .expect("start fails");

    assert!(failed.contains("rpc.token"), "{failed}");
    assert!(!is_running(&recorded_pid(folder.path())));
}

#[test]
fn an_engine_that_never_listens_is_ended_when_the_start_times_out() {
    let folder = tempfile::tempdir().expect("temp dir");
    let binary = script(folder.path(), r#"echo $$ > "$2/pid"; exec sleep 1000"#);

    let failed = Launch::new(&binary, folder.path())
        .timeout(SOON)
        .start()
        .err()
        .expect("start fails");

    assert!(failed.contains("did not listen"), "{failed}");
    // The script writes its pid first thing; a kill that came first may
    // have beaten it, and then nothing is left to find.
    if let Ok(pid) = std::fs::read_to_string(folder.path().join("data/pid")) {
        assert!(!is_running(pid.trim()));
    }
}

#[test]
fn the_server_reports_its_bytes_and_peak_connections() {
    let line = r#"{"sources":{"/bench.bin":{"bytes":123,"attemptsMs":[0]}},"peakOpen":16}"#;

    assert_eq!(
        parse_counts(line),
        Ok(Served {
            bytes: 123,
            peak_open: 16
        })
    );
    assert!(parse_counts(r#"{"sources":{"/bench.bin":{"bytes":123}}}"#).is_err());
    assert!(parse_counts("not json").is_err());
}
