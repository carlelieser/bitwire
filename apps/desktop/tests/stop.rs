//! Stopping an engine that does not stop when asked. This test binary, run
//! as `stand_in`, takes the place of one: it takes a data folder's lock and
//! answers nothing.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use bitwire_desktop::link;
use bw_core::paths;
use bw_engine::{Engine, EngineConfig};

const LOCK: &str = "BITWIRE_TEST_LOCK";
const READY: &str = "BITWIRE_TEST_READY";
const MODE: &str = "BITWIRE_TEST_MODE";
/// Holds the lock until signalled.
const HOLD: &str = "hold";
/// Holds the lock and ignores SIGTERM; Unix only.
const DEAF: &str = "deaf";
/// Holds the lock for a second, then exits.
const BRIEF: &str = "brief";
/// Opens the lock file without locking it.
const OPEN: &str = "open";

const TERMINATE_AFTER: Duration = Duration::from_secs(5);
const KILL_AFTER: Duration = Duration::from_secs(10);

#[test]
#[ignore = "run by the tests below as a process of its own"]
fn stand_in() {
    let (Some(lock), Some(ready)) = (std::env::var_os(LOCK), std::env::var_os(READY)) else {
        return;
    };
    let mode = std::env::var(MODE).unwrap_or_default();
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock)
        .expect("open");
    if mode != OPEN {
        file.try_lock().expect("lock");
    }
    fs::write(ready, b"").expect("ready");
    let held = if mode == BRIEF { 1 } else { 60 };
    std::thread::sleep(Duration::from_secs(held));
}

fn this_binary() -> PathBuf {
    std::env::current_exe().expect("this test binary")
}

fn launcher(mode: &str) -> Command {
    if cfg!(unix) && mode == DEAF {
        // An ignored signal stays ignored across exec.
        let mut command = Command::new("sh");
        command
            .args(["-c", "trap '' TERM; exec \"$0\" \"$@\""])
            .arg(this_binary());
        return command;
    }
    Command::new(this_binary())
}

/// Returns once the stand-in holds or has opened the lock.
fn stand_in_for(data_dir: &Path, mode: &str) -> Child {
    fs::create_dir_all(data_dir).expect("data dir");
    let ready = data_dir.join("ready");
    let child = launcher(mode)
        .args(["--exact", "stand_in", "--ignored", "--test-threads=1"])
        .env(LOCK, paths::lock(data_dir))
        .env(READY, &ready)
        .env(MODE, mode)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !ready.exists() {
        assert!(Instant::now() < deadline, "the stand-in never got ready");
        std::thread::sleep(Duration::from_millis(20));
    }
    child
}

#[cfg(unix)]
fn assert_ended_by(status: ExitStatus, signal: i32) {
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(status.signal(), Some(signal), "{status}");
}

#[cfg(windows)]
fn assert_ended_by(status: ExitStatus, _signal: i32) {
    assert_eq!(status.code(), Some(1), "{status}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_holder_that_ignores_the_request_to_stop_is_terminated_after_5_s() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut holder = stand_in_for(&data_dir, HOLD);

    let asked = Instant::now();
    link::stop_owned(&data_dir, &this_binary(), None)
        .await
        .expect("stop");

    let took = asked.elapsed();
    assert!(took >= TERMINATE_AFTER, "{took:?}");
    assert!(took < KILL_AFTER, "{took:?}");
    assert_ended_by(holder.wait().expect("status"), 15);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_holder_that_ignores_sigterm_is_killed_after_10_s() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut holder = stand_in_for(&data_dir, DEAF);

    let asked = Instant::now();
    link::stop_owned(&data_dir, &this_binary(), None)
        .await
        .expect("stop");

    assert!(asked.elapsed() >= KILL_AFTER, "{:?}", asked.elapsed());
    assert_ended_by(holder.wait().expect("status"), 9);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_lets_go_in_time_is_not_signalled() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut engine = stand_in_for(&data_dir, BRIEF);

    let asked = Instant::now();
    link::stop_owned(&data_dir, &this_binary(), Some(&mut engine))
        .await
        .expect("stop");

    assert!(asked.elapsed() < TERMINATE_AFTER, "{:?}", asked.elapsed());
    let status = engine.try_wait().expect("status").expect("collected");
    assert!(status.success(), "{status}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_process_that_only_opens_the_lock_file_is_left_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut opener = stand_in_for(&data_dir, OPEN);

    let asked = Instant::now();
    let stopped = link::stop_owned(&data_dir, Path::new("bitwired"), None).await;

    let running = opener.try_wait().expect("status");
    opener.kill().expect("kill");
    opener.wait().expect("reap");
    stopped.expect("nothing to stop");
    assert!(asked.elapsed() < TERMINATE_AFTER, "{:?}", asked.elapsed());
    assert!(running.is_none(), "the opener was ended: {running:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_inside_this_process_is_never_signalled() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()))
        .await
        .expect("engine");

    let stopped = link::stop_owned(&data_dir, &this_binary(), None).await;

    assert_eq!(stopped, Err("The engine didn't stop in time.".into()));
    engine.shutdown().await;
}
