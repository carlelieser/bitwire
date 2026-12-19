//! NFR-R1 kill loop. The engine is killed (`SIGKILL`, `TerminateProcess`
//! on Windows) at random moments and restarted, against a server that
//! outlives every kill. Each download must finish intact, no checkpointed
//! block may be fetched again, and a kill may lose about 2 s of progress.
//!
//! The test runs its own binary as the engine process. It is ignored by a
//! plain `cargo test`; CI runs it with `--ignored`. `BITWIRE_CRASH_KILLS`
//! and `BITWIRE_CRASH_DOWNLOADS` set the scale (50 and 5 by default; the
//! nightly run uses 1,000 and 50).

mod checks;
mod child;

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use bw_testkit::server::{FaultServer, Resource};
use bytes::Bytes;

use crate::checks::{Checker, Run, Snapshot};

/// Bytes per second each connection gets.
const RATE: u64 = 64 * 1024;
/// A kill comes this long after a start, at random; long runs test the
/// 2 s bound, short ones kill during startup.
const KILL_AFTER_MS: std::ops::Range<u64> = 100..5_000;
/// Jobs the default queue runs at once, and connections each may use.
const ACTIVE_JOBS: u64 = 3;
const CONNECTIONS_PER_JOB: u64 = 8;

#[test]
#[ignore = "the engine process the kill loop starts and kills"]
fn engine_child() {
    child::run();
}

struct Scale {
    kills: u32,
    downloads: u64,
}

impl Scale {
    fn from_env() -> Self {
        let read = |name: &str, default: u64| {
            std::env::var(name)
                .ok()
                .and_then(|value| value.parse().ok())
                .unwrap_or(default)
        };
        Self {
            kills: u32::try_from(read("BITWIRE_CRASH_KILLS", 50)).expect("a kill count"),
            downloads: read("BITWIRE_CRASH_DOWNLOADS", 5).max(1),
        }
    }

    /// Big enough that the downloads outlast the kills: the throughput here
    /// is a ceiling that startups and probes never reach.
    fn file_size(&self) -> u64 {
        let throughput = self.downloads.min(ACTIVE_JOBS) * CONNECTIONS_PER_JOB * RATE;
        let mean_run_ms = (KILL_AFTER_MS.start + KILL_AFTER_MS.end) / 2;
        let total = u64::from(self.kills) * mean_run_ms * throughput / 1_000;
        let block = 64 * 1024;
        (total / self.downloads).max(8 * 1024 * 1024).div_ceil(block) * block
    }
}

fn body(size: u64) -> Bytes {
    let mut random = fastrand::Rng::with_seed(7);
    (0..size).map(|_| random.u8(..)).collect()
}

fn paths(scale: &Scale) -> Vec<String> {
    (0..scale.downloads)
        .map(|index| format!("/file-{index}.bin"))
        .collect()
}

fn spawn(dir: &Path, server: &FaultServer, paths: &[String]) -> Child {
    let urls: Vec<String> = paths.iter().map(|path| server.url(path).to_string()).collect();
    Command::new(std::env::current_exe().expect("the test binary"))
        .args(["--exact", "engine_child", "--ignored", "--test-threads", "1"])
        .env(child::DIR_VAR, dir)
        .env(child::URLS_VAR, urls.join("\n"))
        .stdout(Stdio::null())
        .spawn()
        .expect("the engine process starts")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a kill loop of about a minute; CI runs it"]
async fn killed_engines_resume_without_losing_checkpointed_work() {
    let scale = Scale::from_env();
    let server = FaultServer::start().await;
    let checker = Checker {
        body: body(scale.file_size()),
        dir: tempfile::tempdir().expect("temp dir").keep(),
        connections: ACTIVE_JOBS * CONNECTIONS_PER_JOB,
    };
    let paths = paths(&scale);
    for path in &paths {
        server.serve(path, Resource::new(checker.body.clone()));
    }
    server.limit_rate(Some(RATE));

    let mut snapshot = Snapshot::default();
    for _ in 0..scale.kills {
        let run = Run::begin(&server);
        let mut engine = spawn(&checker.dir, &server, &paths);
        tokio::time::sleep(Duration::from_millis(fastrand::u64(KILL_AFTER_MS))).await;
        let has_finished = engine.try_wait().expect("engine status").is_some();
        if !has_finished {
            engine.kill().expect("kill the engine");
        }
        engine.wait().expect("the engine ends");
        snapshot = checker.check(&server, &run, &snapshot).await;
        if has_finished {
            break;
        }
    }
    finish(&checker, &server, &paths, &snapshot).await;
    std::fs::remove_dir_all(&checker.dir).expect("clean up");
}

/// Lets the engine run to the end, then checks every file.
async fn finish(checker: &Checker, server: &FaultServer, paths: &[String], snapshot: &Snapshot) {
    let run = Run::begin(server);
    let mut engine = spawn(&checker.dir, server, paths);
    let deadline = Instant::now() + Duration::from_secs(600);
    let status = loop {
        if let Some(status) = engine.try_wait().expect("engine status") {
            break status;
        }
        assert!(Instant::now() < deadline, "the downloads did not finish");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(status.success(), "the engine failed: {status}");
    checker.check(server, &run, snapshot).await;
    let folder = child::downloads(&checker.dir);
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .expect("the download folder")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected: Vec<String> = paths
        .iter()
        .map(|path| path.trim_start_matches('/').to_owned())
        .collect();
    expected.sort();
    assert_eq!(
        names, expected,
        "exactly the finished files remain, with no parts or copies"
    );
    for name in &names {
        let file = std::fs::read(folder.join(name)).expect("a finished file");
        assert!(file == checker.body, "{name} differs from the source");
    }
}
