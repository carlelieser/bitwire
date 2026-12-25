//! A generation ends, and its pending calls are rejected, only when its
//! connection has actually closed (ARCHITECTURE §10.1, #373): Restart to
//! update with nothing to install leaves the session and its calls alone.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bitwire_desktop::call_failure::{CallFailure, Rejection};
use bitwire_desktop::link::Owned;
use bitwire_desktop::session::{self, Connection, StopEngine, Stopping};
use bitwire_desktop::update::Installation;
use serde_json::{Value, json};
use tauri::App;
use tauri::Manager;
use tauri::test::MockRuntime;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::support::{FakeDesk, Running, app, app_stopped_by, connect, engine, engine_at};

pub(super) struct Held {
    pub(super) input: String,
    pub(super) asked: oneshot::Receiver<()>,
    pub(super) answer: oneshot::Sender<()>,
}

pub(super) async fn held_server() -> Held {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listen");
    let input = format!("http://{}/held.iso", listener.local_addr().expect("address"));
    let (told, asked) = oneshot::channel();
    let (answer, answered) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("a request");
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(stream.read_u8().await.expect("a request"));
        }
        told.send(()).expect("the test waits");
        drop(answered.await);
        let reply = b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\nconnection: close\r\n\r\nheld";
        drop(stream.write_all(reply).await);
    });
    Held { input, asked, answer }
}

pub(super) fn probe(app: &App<MockRuntime>, input: &str) -> JoinHandle<Result<Value, Rejection>> {
    let params = json!({ "input": input });
    tokio::spawn(session::engine_call(
        app.handle().clone(),
        "job.probe".to_owned(),
        params,
    ))
}

pub(super) async fn asked(asked: oneshot::Receiver<()>, probed: &mut JoinHandle<Result<Value, Rejection>>) {
    tokio::select! {
        told = asked => told.expect("asked"),
        ended = probed => panic!("the probe ended before the engine fetched anything: {ended:?}"),
    }
}

pub(super) async fn generation(app: &App<MockRuntime>) -> u64 {
    let joined = session::engine_connect(app.handle().clone(), app.state::<Connection>()).await;
    joined.expect("joined").generation
}

async fn update_during_a_probe(keep: impl FnOnce(&Path)) -> (Result<Value, Rejection>, Installation, u64) {
    let running = engine().await;
    let app = app(&Arc::new(FakeDesk::default()), &running.data_dir);
    connect(&app).await;
    keep(&running.data_dir.join("updates"));
    let held = held_server().await;
    let mut probed = probe(&app, &held.input);
    asked(held.asked, &mut probed).await;

    let updated = session::update(app.handle()).await;
    held.answer.send(()).expect("the server waits");
    let reply = probed.await.expect("joined");
    let after = generation(&app).await;
    stop(running).await;
    (reply, updated, after)
}

async fn stop(running: Running) {
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn restart_to_update_with_no_update_kept_leaves_a_call_out_its_real_reply() {
    let (reply, updated, after) = update_during_a_probe(|_| ()).await;

    assert_eq!(updated, Installation::NothingKept);
    assert!(reply.is_ok(), "the probe failed: {reply:?}");
    assert_eq!(after, 1, "a new generation began on the same running engine");
}

#[tokio::test(flavor = "multi_thread")]
async fn restart_to_update_with_a_damaged_update_kept_leaves_a_call_out_its_real_reply() {
    let damage = |folder: &Path| {
        std::fs::create_dir_all(folder).expect("folder");
        std::fs::write(folder.join("release.json"), "not a release").expect("release");
        std::fs::write(folder.join("package"), "not a package").expect("package");
    };
    let (reply, updated, after) = update_during_a_probe(damage).await;

    assert_eq!(updated, Installation::Damaged);
    assert!(reply.is_ok(), "the probe failed: {reply:?}");
    assert_eq!(after, 1, "a new generation began on the same running engine");
}

struct FailingStop;

impl StopEngine for FailingStop {
    fn stop<'a>(&'a self, _: &'a Path, _: Option<&'a mut dyn Owned>) -> Stopping<'a> {
        Box::pin(async { Err("The engine didn't stop in time.".to_owned()) })
    }
}

pub(super) async fn with_a_stop_that_fails(
    act: impl AsyncFnOnce(&App<MockRuntime>) -> bool,
) -> (bool, Result<Value, Rejection>, u64) {
    let running = engine().await;
    let app = app_stopped_by(
        &Arc::new(FakeDesk::default()),
        &running.data_dir,
        Box::new(FailingStop),
    );
    connect(&app).await;
    let held = held_server().await;
    let mut probed = probe(&app, &held.input);
    asked(held.asked, &mut probed).await;

    let failed = act(&app).await;
    held.answer.send(()).expect("the server waits");
    let reply = probed.await.expect("joined");
    let after = generation(&app).await;
    stop(running).await;
    (failed, reply, after)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_whose_stop_fails_keeps_the_session_and_a_call_out_its_real_reply() {
    let (failed, reply, after) =
        with_a_stop_that_fails(async |app| session::restart(app.handle()).await.is_err()).await;

    assert!(failed, "the restart was not reported as failed");
    assert!(reply.is_ok(), "the probe failed: {reply:?}");
    assert_eq!(after, 1, "the session was given up though its engine still ran");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_that_fails_keeps_the_session_and_a_call_out_its_real_reply() {
    let (failed, reply, after) =
        with_a_stop_that_fails(async |app| session::stop(app.handle()).await.is_err()).await;

    assert!(failed, "the stop was not reported as failed");
    assert!(reply.is_ok(), "the probe failed: {reply:?}");
    assert_eq!(after, 1, "the session was given up though its engine still ran");
}

pub(super) struct Exiting {
    pub(super) exit: oneshot::Sender<()>,
    pub(super) thread: std::thread::JoinHandle<()>,
}

pub(super) fn engine_that_exits(dir: PathBuf, started: oneshot::Sender<()>) -> Exiting {
    let (exit, exited) = oneshot::channel::<()>();
    let thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        runtime.block_on(async move {
            let engine = engine_at(&dir, &[]).await;
            started.send(()).expect("the test waits");
            drop(exited.await);
            // Not shut down: its connections end with its runtime.
            drop(engine);
        });
        runtime.shutdown_timeout(Duration::ZERO);
    });
    Exiting { exit, thread }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_out_when_the_engine_really_stops_fails_as_stale() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (started, running) = oneshot::channel();
    let exiting = engine_that_exits(dir.path().to_owned(), started);
    running.await.expect("started");
    let app = app(&Arc::new(FakeDesk::default()), &dir.path().join("data"));
    connect(&app).await;
    let held = held_server().await;
    let mut probed = probe(&app, &held.input);
    asked(held.asked, &mut probed).await;

    exiting.exit.send(()).expect("the engine waits");
    let reply = probed.await.expect("joined");
    exiting.thread.join().expect("exited");
    let again = engine_at(dir.path(), &[]).await;
    let newest = generation(&app).await;
    again.shutdown().await;
    drop(held.answer);

    let Err(Rejection { failure, generation }) = reply else {
        panic!("the probe was answered after its engine stopped: {reply:?}");
    };
    assert!(matches!(failure, CallFailure::Closed { .. }), "{failure:?}");
    assert_eq!((generation, newest), (1, 2));
}
