//! Stopping an engine that does not stop when asked, on a clock that moves
//! only when the test moves it. This test binary, run as `stand_in`, takes
//! the place of one: it takes a data folder's lock and answers nothing.

mod clock;

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Lines, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::time::Duration;

use bitwire_desktop::link::Stopper;
use bw_core::paths;
use bw_engine::{Engine, EngineConfig, NoPolicy};
use clock::ManualClock;

const LOCK: &str = "BITWIRE_TEST_LOCK";
const MODE: &str = "BITWIRE_TEST_MODE";
/// Holds the lock until its input closes.
const HOLD: &str = "hold";
/// As `HOLD`, and ignores SIGTERM; Unix only.
const DEAF: &str = "deaf";
/// Lets go of the lock once its input closes, then exits.
const BRIEF: &str = "brief";
/// Opens the lock file without locking it, until its input closes.
const OPEN: &str = "open";
/// What the stand-in says, on stderr, once it holds or has opened the lock.
const READY: &str = "stand-in: ready";
/// What a `BRIEF` stand-in says once it let go.
const RELEASED: &str = "stand-in: released";

/// The steps FEATURES "Engine connection" names, counted from asking.
const TERMINATE_AFTER: Duration = Duration::from_secs(5);
const KILL_AFTER: Duration = Duration::from_secs(10);
const GIVE_UP_AFTER: Duration = Duration::from_secs(15);

#[test]
#[ignore = "run by the tests below as a process of its own"]
fn stand_in() {
    let Some(lock) = std::env::var_os(LOCK) else {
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
    say(READY);
    std::io::stdin().read_to_end(&mut Vec::new()).expect("input");
    if mode == BRIEF {
        file.unlock().expect("unlock");
        say(RELEASED);
    }
}

fn say(line: &str) {
    let mut said = std::io::stderr();
    writeln!(said, "{line}").expect("say");
}

struct StandIn {
    process: Child,
    said: Lines<BufReader<ChildStderr>>,
}

impl StandIn {
    fn wait_for(&mut self, line: &str) {
        let mut said = self
            .said
            .by_ref()
            .map(|said| said.expect("the stand-in's output"));
        assert!(
            said.any(|said| said == line),
            "the stand-in ended before saying {line:?}"
        );
    }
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

/// Returns once the stand-in holds or has opened the lock. It keeps it
/// until its input closes, at the latest when the returned value drops.
fn stand_in_for(data_dir: &Path, mode: &str) -> StandIn {
    fs::create_dir_all(data_dir).expect("data dir");
    let mut process = launcher(mode)
        .args([
            "--exact",
            "stand_in",
            "--ignored",
            "--test-threads=1",
            "--nocapture",
        ])
        .env(LOCK, paths::lock(data_dir))
        .env(MODE, mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let said = BufReader::new(process.stderr.take().expect("stderr")).lines();
    let mut stand_in = StandIn { process, said };
    stand_in.wait_for(READY);
    stand_in
}

fn assert_running(process: &mut Child, wake: Duration) {
    let status = process.try_wait().expect("status");
    assert!(status.is_none(), "ended before {wake:?}: {status:?}");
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

/// Stops a holder that ends only when signalled, which it must be at
/// `signalled_at` and not before. Returns how it ended.
async fn stop_signalled(mode: &str, signalled_at: Duration) -> (ExitStatus, Duration) {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut holder = stand_in_for(&data_dir, mode);
    let (clock, engine) = (ManualClock::new(), this_binary());
    let stopper = Stopper {
        engine: &engine,
        clock: &clock,
    };
    let mut ended = None;

    let stopped = clock
        .run(stopper.stop(&data_dir, None), |wake| {
            if wake <= signalled_at {
                assert_running(&mut holder.process, wake);
            } else if ended.is_none() {
                // Signalled; the clock stays put until it is gone.
                ended = Some(holder.process.wait().expect("status"));
            }
        })
        .await;

    stopped.expect("stop");
    let status = ended.map_or_else(|| holder.process.wait(), Ok);
    (status.expect("status"), clock.elapsed())
}

#[tokio::test]
async fn a_holder_that_ignores_the_request_to_stop_is_terminated_after_5_s() {
    let (status, stopped_at) = stop_signalled(HOLD, TERMINATE_AFTER).await;

    assert_ended_by(status, 15);
    assert!(
        (TERMINATE_AFTER..KILL_AFTER).contains(&stopped_at),
        "{stopped_at:?}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_holder_that_ignores_sigterm_is_killed_after_10_s() {
    let (status, stopped_at) = stop_signalled(DEAF, KILL_AFTER).await;

    assert_ended_by(status, 9);
    assert!(
        (KILL_AFTER..GIVE_UP_AFTER).contains(&stopped_at),
        "{stopped_at:?}"
    );
}

#[tokio::test]
async fn an_engine_that_lets_go_in_time_is_not_signalled() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let StandIn {
        mut process,
        mut said,
    } = stand_in_for(&data_dir, BRIEF);
    let mut input = process.stdin.take();
    let (clock, engine) = (ManualClock::new(), this_binary());
    let stopper = Stopper {
        engine: &engine,
        clock: &clock,
    };
    let mut released_at = None;

    let stopped = clock
        .run(stopper.stop(&data_dir, Some(&mut process)), |wake| {
            // Closing its input lets it go; the clock stays put until it has.
            if input.take().is_some() {
                let mut lines = said.by_ref().map(|line| line.expect("the stand-in's output"));
                assert!(lines.any(|line| line == RELEASED), "the stand-in never let go");
                released_at = Some(wake);
            }
        })
        .await;

    stopped.expect("stop");
    assert!(
        released_at.is_some_and(|wake| wake < TERMINATE_AFTER),
        "{released_at:?}"
    );
    let status = process.wait().expect("status");
    assert!(status.success(), "{status}");
}

#[tokio::test]
async fn a_process_that_only_opens_the_lock_file_is_left_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut opener = stand_in_for(&data_dir, OPEN);
    let clock = ManualClock::new();
    let stopper = Stopper {
        engine: Path::new("bitwired"),
        clock: &clock,
    };

    let stopped = clock.run(stopper.stop(&data_dir, None), |_| {}).await;

    stopped.expect("nothing to stop");
    assert_eq!(clock.elapsed(), Duration::ZERO);
    assert_running(&mut opener.process, clock.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_inside_this_process_is_never_signalled() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    let (clock, binary) = (ManualClock::new(), this_binary());
    let stopper = Stopper {
        engine: &binary,
        clock: &clock,
    };

    let stopped = clock.run(stopper.stop(&data_dir, None), |_| {}).await;

    assert_eq!(stopped, Err("The engine didn't stop in time.".into()));
    assert_eq!(clock.elapsed(), GIVE_UP_AFTER);
    engine.shutdown().await;
}
