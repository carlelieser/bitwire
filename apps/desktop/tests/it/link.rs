//! The shell's engine link against a real engine in a temporary data folder.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitwire_desktop::link::{self, Connect, Failure, Folders, Launch};
use bw_core::paths::{self, Endpoint};
use bw_engine::{Engine, EngineConfig, NoPolicy};
use bw_rpc_client::{Client, location};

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
            .starts_with("Bitwire can't start the engine: no-such-engine: "),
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
    let (client, _) = link::open(&Folders::in_data(data_dir.clone()), Path::new("no-such-engine"))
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
    async fn start(&self) -> Result<(Client, Option<link::Started>), Failure> {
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
    async fn start(&self) -> Result<(Client, Option<link::Started>), Failure> {
        self.0.start().await
    }
}

/// The token is the engine's own, as a client reads no file but the
/// user's private one (A-167).
#[tokio::test(flavor = "multi_thread")]
async fn an_event_connection_closed_unanswered_reads_as_unreachable() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    let leaving = Leaving::new(&Endpoint::Pipe(String::new()));

    let error = link::events_through(&leaving, &data_dir)
        .await
        .map(|_| ())
        .expect_err("nothing answered");

    assert!(
        error.starts_with("Bitwire can't reach the engine for updates: "),
        "{error}"
    );
    engine.shutdown().await;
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

const STALE_DATA_DIR: &str = "BITWIRE_TEST_STALE_RECORD_DATA_DIR";

/// Run as a process of its own, so `XDG_RUNTIME_DIR` names a temporary
/// folder and never the user's.
#[test]
fn stop_asks_the_engine_where_it_listens_past_a_stale_record() {
    let dir = tempfile::tempdir().expect("temp dir");
    let child = bw_testkit::executable::test_name(module_path!(), "stops_past_a_stale_record");
    let output = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", "--ignored", "--test-threads=1", "--nocapture"])
        .arg(child)
        .env(STALE_DATA_DIR, dir.path().join("data"))
        .env("XDG_RUNTIME_DIR", dir.path().join("run"))
        .output()
        .expect("run the stop as a process of its own");

    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(said.contains("1 passed"), "{said}");
}

#[test]
#[ignore = "run by the test above as a process of its own"]
fn stops_past_a_stale_record() {
    let Some(data_dir) = std::env::var_os(STALE_DATA_DIR) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    runtime.block_on(stop_past(PathBuf::from(data_dir)));
}

/// Stops the engine of `data_dir`, located as `bitwired` locates itself,
/// past a record naming where nothing listens.
async fn stop_past(data_dir: PathBuf) {
    let located = location::this_user(Some(&data_dir)).expect("a data folder is a location");
    let engine = Engine::start(EngineConfig::at(located).with_policy(Arc::new(NoPolicy)))
        .await
        .expect("engine");
    let running = tokio::spawn(async move {
        engine.stop_requested().await;
        engine.shutdown().await;
    });
    let stale = Endpoint::Socket(data_dir.join("stale.sock"))
        .record()
        .expect("a record");
    std::fs::write(paths::endpoint_record(&data_dir), stale).expect("write a stale record");

    link::stop(&data_dir).await.expect("stop");

    running.await.expect("the engine was asked to stop");
}
