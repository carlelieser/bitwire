//! The shell's engine link against a real engine in a temporary data folder.

use std::io;
use std::path::Path;
use std::process::Child;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitwire_desktop::link::{self, Connect, Failure, Folders, Launch};
use bw_core::paths::{self, Endpoint};
use bw_engine::{Engine, EngineConfig, NoPolicy};
use bw_rpc_client::Client;

#[tokio::test(flavor = "multi_thread")]
async fn connects_to_a_running_engine_without_starting_another() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");

    let (_client, info) = link::open(&Folders::in_data(data_dir.clone()), Path::new("no-such-engine"))
        .await
        .expect("connect");

    assert_eq!(info.api_version, 1);
    assert!(!info.engine.is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_hello_gives_the_engines_reason_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    std::fs::write(paths::token(&data_dir), "not-the-token").expect("write a wrong token");

    let error = link::open(&Folders::in_data(data_dir), Path::new("no-such-engine"))
        .await
        .map(|(_, info)| info)
        .expect_err("a wrong token is refused");

    assert_eq!(error.cause, "The engine refused the connection: invalid token.");
    engine.shutdown().await;
}

#[tokio::test]
async fn says_why_when_the_engine_cannot_be_started() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = link::open(
        &Folders::in_data(dir.path().join("data")),
        Path::new("no-such-engine"),
    )
    .await
    .map(|(_, info)| info)
    .expect_err("nothing to start");

    assert!(
        error
            .cause
            .starts_with("Bitwire can't start the engine at no-such-engine"),
        "{error}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn says_why_when_the_engine_exits_while_starting() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = link::open(&Folders::in_data(dir.path().join("data")), Path::new("false"))
        .await
        .map(|(_, info)| info)
        .expect_err("engine exits");

    assert!(
        error.cause.starts_with("The engine stopped while starting"),
        "{error}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_event_connection_receives_job_events() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut config = EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy));
    config.download_dir = dir.path().join("downloads");
    let engine = Engine::start(config).await.expect("engine");
    let (mut client, _) = link::open(&Folders::in_data(data_dir.clone()), Path::new("no-such-engine"))
        .await
        .expect("connect");
    let events = link::open_events(&data_dir).await.expect("events");
    let (sender, mut received) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(link::forward(events, move |notification| {
        drop(sender.send(notification.method))
    }));

    let unreachable = "http://127.0.0.1:9/file.bin";
    client
        .call("job.add", serde_json::json!({ "inputs": [unreachable] }))
        .await
        .expect("job.add");

    let first = received.recv().await;
    assert_eq!(first.as_deref(), Some("job.added"));
    engine.shutdown().await;
}

/// Reaches an engine on its way out: the first connection is closed before
/// it is answered; starting connects to `started`, the engine that took
/// over, and counts each start.
struct Leaving {
    started: Endpoint,
    starts: AtomicUsize,
}

impl Leaving {
    fn new(started: &Endpoint) -> Self {
        Self {
            started: started.clone(),
            starts: AtomicUsize::new(0),
        }
    }
}

impl Connect for Leaving {
    async fn connect(&self) -> io::Result<Client> {
        let (client, engine) = tokio::io::duplex(64);
        drop(engine);
        Ok(Client::over(client))
    }
}

impl Launch for Leaving {
    async fn start(&self) -> Result<(Client, Option<Child>), Failure> {
        self.starts.fetch_add(1, Ordering::SeqCst);
        let client = Client::connect(&self.started).await;
        let client = client.map_err(|error| Failure::from(error.to_string()))?;
        Ok((client, None))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_closes_the_connection_unanswered_is_started_again() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    let leaving = Leaving::new(engine.endpoint());

    let opened = link::open_through(&leaving, &data_dir).await;

    let (_client, info, _) = opened.expect("connected to the engine started after");
    assert_eq!(info.api_version, 1);
    assert_eq!(leaving.starts.load(Ordering::SeqCst), 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hello_the_engine_refuses_starts_no_engine() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    std::fs::write(paths::token(&data_dir), "not-the-token").expect("write a wrong token");
    let leaving = Leaving::new(engine.endpoint());

    let error = link::open_through(&Listening(&leaving), &data_dir)
        .await
        .map(|(_, info, _)| info)
        .expect_err("a wrong token is refused");

    assert_eq!(error.cause, "The engine refused the connection: invalid token.");
    assert_eq!(leaving.starts.load(Ordering::SeqCst), 0);
    engine.shutdown().await;
}

/// As [`Leaving`], but connecting reaches the engine that listens.
struct Listening<'a>(&'a Leaving);

impl Connect for Listening<'_> {
    async fn connect(&self) -> io::Result<Client> {
        Client::connect(&self.0.started).await
    }
}

impl Launch for Listening<'_> {
    async fn start(&self) -> Result<(Client, Option<Child>), Failure> {
        self.0.start().await
    }
}

#[tokio::test]
async fn an_event_connection_closed_unanswered_reads_as_unreachable() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(paths::token(dir.path()), "a-token").expect("write a token");
    let leaving = Leaving::new(&Endpoint::Pipe(String::new()));

    let error = link::events_through(&leaving, dir.path())
        .await
        .map(|_| ())
        .expect_err("nothing answered");

    assert!(
        error.starts_with("Bitwire can't reach the engine for updates: "),
        "{error}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_returns_once_the_engine_no_longer_listens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    let running = tokio::spawn(async move {
        engine.stop_requested().await;
        engine.shutdown().await;
    });

    link::stop(&data_dir).await.expect("stop");

    running.await.expect("the engine was asked to stop");
    let gone = link::open(&Folders::in_data(data_dir.clone()), Path::new("no-such-engine")).await;
    assert!(gone.is_err(), "the engine still listens");
    link::stop(&data_dir).await.expect("nothing left to stop");
}

/// Stands in for an engine that finds the data folder taken once.
#[cfg(unix)]
#[tokio::test]
async fn an_engine_that_found_the_folder_taken_is_tried_again() {
    let dir = tempfile::tempdir().expect("temp dir");
    let script = dir.path().join("engine.sh");
    let tried = dir.path().join("tried");
    let text = format!(
        "#!/bin/sh\nif [ -e '{0}' ]; then exit 7; fi\ntouch '{0}'\nexit 3\n",
        tried.display()
    );
    write_executable(&script, &text);

    let error = link::open(&Folders::in_data(dir.path().join("data")), &script)
        .await
        .map(|(_, info)| info)
        .expect_err("the second try stops with another status");

    assert!(error.cause.contains("exit status: 7"), "{error}");
}

/// Writes an executable from a child process. A file this process writes
/// can be held open for writing by a child another test forks at that
/// moment, and running it then fails with ETXTBSY.
#[cfg(unix)]
fn write_executable(path: &Path, text: &str) {
    let status = std::process::Command::new("sh")
        .args(["-c", "printf '%s' \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .arg(text)
        .status()
        .expect("spawn sh");
    assert!(status.success(), "writing {} failed: {status}", path.display());
}

/// Starts a stand-in engine that runs until killed, having rewritten the
/// endpoint record to `listening` before it returns, as an engine that
/// listens elsewhere does once it starts.
#[cfg(unix)]
struct Relisting {
    listening: Endpoint,
}

#[cfg(unix)]
impl link::Spawn for Relisting {
    fn spawn(&self, folders: &Folders) -> Result<link::Spawned, String> {
        let record = self.listening.record().expect("a record");
        std::fs::write(paths::endpoint_record(&folders.data), record).expect("write record");
        let child = std::process::Command::new("sleep")
            .arg("600")
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawn sleep");
        Ok(link::Spawned::new(child))
    }
}

// The record names a socket nothing listens on, as one left by an engine
// started from ssh does, and the engine listens elsewhere; the stand-in
// rewrites the record before its spawn returns, so the first try after it
// can find the engine whatever the timing.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_stale_record_is_read_again_while_the_started_engine_comes_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut config = EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy));
    config.endpoint = Endpoint::Socket(dir.path().join("run.sock"));
    let engine = Engine::start(config).await.expect("engine");
    let stale = Endpoint::Socket(data_dir.join("stale.sock")).record().expect("a record");
    std::fs::write(paths::endpoint_record(&data_dir), stale).expect("write a stale record");
    let folders = Folders::in_data(data_dir.clone());
    let relisting = Relisting {
        listening: engine.endpoint().clone(),
    };
    let pace = link::Pace {
        poll: std::time::Duration::ZERO,
        attempts: 3,
        restart: std::time::Duration::ZERO,
    };
    let installed = link::Installed {
        folders: &folders,
        engine: &relisting,
        pace,
    };

    let opened = link::open_through(&installed, &data_dir).await;

    let (_client, info, process) = opened.expect("connected to the engine where it now listens");
    assert_eq!(info.api_version, 1);
    let mut process = process.expect("the stand-in still runs");
    process.kill().expect("kill the stand-in");
    process.wait().expect("reap the stand-in");
    engine.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn the_engine_works_in_its_data_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let script = dir.path().join("engine.sh");
    let worked_in = dir.path().join("worked-in");
    write_executable(&script, &format!("#!/bin/sh\npwd -P > '{}'\n", worked_in.display()));
    let data_dir = dir.path().join("data");

    let stopped = link::open(&Folders::in_data(data_dir.clone()), &script).await;

    assert!(stopped.is_err(), "the stand-in never listens");
    let worked_in = std::fs::read_to_string(&worked_in).expect("the stand-in ran");
    let data_dir = data_dir.canonicalize().expect("the data folder exists");
    assert_eq!(worked_in.trim_end(), data_dir.display().to_string());
}
