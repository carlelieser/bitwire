//! The shell's own run-event handler and engine connection, on Tauri's mock
//! runtime against a real engine in a temporary folder, call what the
//! notifications and the clipboard monitor need of them (ARCHITECTURE §13).

#[path = "stop/clock.rs"]
#[allow(dead_code, reason = "only the clock itself is needed here")]
mod clock;

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::link::Folders;
use bitwire_desktop::notify::content::{Answer, Effect, Kind, Notification, Response, Switches};
use bitwire_desktop::notify::desk::Desk;
use bitwire_desktop::notify::{self, Alerts};
use bitwire_desktop::session::{self, Connection};
use bitwire_desktop::tray::limits::Limits;
use bitwire_desktop::tray::on_menu;
use bitwire_desktop::{clipboard, limit_window, on_run_event, tray::Tray, update::Updates};
use bw_engine::{Engine, EngineConfig};
use clock::ManualClock;
use serde_json::{Value, json};
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, AppHandle, Listener, Manager, RunEvent};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

const EARLIER_RUN: &str = "bitwire-0123456789abcdef0123456789abcdef";

/// What the shell asked of the system.
#[derive(Default)]
struct Told {
    shown: Vec<Notification>,
    stops: usize,
    ran: Vec<Effect>,
}

#[derive(Default)]
struct FakeDesk(Mutex<Told>);

impl FakeDesk {
    fn told(&self) -> std::sync::MutexGuard<'_, Told> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Desk<MockRuntime> for FakeDesk {
    fn show(&self, _app: &AppHandle<MockRuntime>, notification: Notification) {
        self.told().shown.push(notification);
    }

    fn stop(&self, _app: &AppHandle<MockRuntime>) {
        self.told().stops += 1;
    }

    fn run(&self, _app: &AppHandle<MockRuntime>, effect: Effect) {
        self.told().ran.push(effect);
    }
}

/// The app's state as `run` manages it, over `desk`, for the engine in `data_dir`.
fn app(desk: &Arc<FakeDesk>, data_dir: &Path) -> App<MockRuntime> {
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Connection::new(Some(Folders::in_data(data_dir.to_owned()))));
    app.manage(Tray::default());
    app.manage(Updates::default());
    app.manage(clipboard::Watching::default());
    let desk: Arc<dyn Desk<MockRuntime>> = Arc::clone(desk) as _;
    app.manage(Alerts::new(Arc::new(ManualClock::new()), desk));
    app
}

struct Running {
    engine: Engine,
    data_dir: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

async fn engine() -> Running {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let mut config = EngineConfig::for_data_dir(data_dir.clone());
    config.download_dir = dir.path().join("downloads");
    let engine = Engine::start(config).await.expect("engine");
    Running {
        engine,
        data_dir,
        _dir: dir,
    }
}

async fn connect(app: &App<MockRuntime>) {
    let handle = app.handle().clone();
    session::engine_connect(handle, app.state::<Connection>())
        .await
        .expect("connected");
}

/// Each `engine-event` the windows are told, as `{ method, params }`.
fn engine_events(app: &App<MockRuntime>) -> mpsc::UnboundedReceiver<Value> {
    let (sender, events) = mpsc::unbounded_channel();
    app.listen_any("engine-event", move |event| {
        let told: Value = serde_json::from_str(event.payload()).expect("an engine event");
        drop(sender.send(told));
    });
    events
}

/// Waits for the windows to be told an engine event that `matches`.
async fn told_of(events: &mut mpsc::UnboundedReceiver<Value>, matches: impl Fn(&Value) -> bool) {
    while let Some(event) = events.recv().await {
        if matches(&event) {
            return;
        }
    }
    panic!("the engine events ended");
}

/// Answers every request with 404, which fails a download for good.
async fn missing_file_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listen");
    let address = format!("http://{}/missing.iso", listener.local_addr().expect("address"));
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(stream.read_u8().await.expect("a request"));
            }
            let answer = b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
            stream.write_all(answer).await.expect("an answer");
        }
    });
    address
}

#[test]
fn quitting_asks_the_system_to_remove_what_no_later_run_can_answer() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());

    on_run_event(app.handle(), RunEvent::Ready);
    let before_exit = desk.told().stops;
    on_run_event(app.handle(), RunEvent::Exit);

    assert_eq!((before_exit, desk.told().stops), (0, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn connecting_does_what_a_notification_asked_of_the_engine_before() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let open = Effect::OpenJob { id: "a".to_owned() };
    let answer = Answer {
        id: EARLIER_RUN.to_owned(),
        response: Response::Default,
        carried: Some(open.clone()),
    };

    notify::answer(app.handle(), &answer);
    let before = desk.told().ran.clone();
    connect(&app).await;

    assert_eq!((before, desk.told().ran.clone()), (vec![], vec![open]));
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_clipboard_monitor_follows_the_engines_settings_once_connected() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let mut events = engine_events(&app);
    connect(&app).await;

    let patch = json!({ "clipboard.enabled": true, "clipboard.extensions": ["iso"] });
    session::request(app.handle(), "settings.patch", patch)
        .await
        .expect("patched");
    told_of(&mut events, |event| event["method"] == "settings.changed").await;

    let watching = app.state::<clipboard::Watching>().current();
    assert_eq!(watching, Some(vec!["iso".to_owned()]));
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_fails_while_nobody_looks_is_notified_once_connected() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    notify::apply_switches(app.handle(), Switches::default());
    let mut events = engine_events(&app);
    connect(&app).await;

    let input = missing_file_server().await;
    session::request(app.handle(), "job.add", json!({ "inputs": [input] }))
        .await
        .expect("added");
    told_of(&mut events, |event| {
        event["method"] == "job.state" && event["params"]["job"]["state"] == "failed"
    })
    .await;

    let kinds: Vec<Kind> = desk.told().shown.iter().map(|shown| shown.kind).collect();
    assert_eq!(kinds, [Kind::Failed]);
    running.engine.shutdown().await;
}

/// The tray has read the engine's settings: the presets are the defaults then.
fn is_loaded(limits: &Limits) -> bool {
    !limits.presets.is_empty()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tray_menu_follows_the_engines_speed_limit_once_connected() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let mut limits = app.state::<Tray>().limits();
    connect(&app).await;
    limits.wait_for(is_loaded).await.expect("loaded");

    let patch = json!({ "limits.download": "5MB", "limits.presets": ["2MB", "7MB"] });
    session::request(app.handle(), "settings.patch", patch)
        .await
        .expect("patched");
    let seen = limits
        .wait_for(|seen| seen.current == Some(5_000_000) && seen.presets == [2_000_000, 7_000_000])
        .await;

    assert!(seen.is_ok());
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn choosing_a_speed_limit_in_the_tray_menu_sets_it_in_the_engine() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let mut limits = app.state::<Tray>().limits();
    connect(&app).await;
    limits.wait_for(is_loaded).await.expect("loaded");

    on_menu(app.handle(), "limit:7000000");
    let set = limits
        .wait_for(|seen| seen.current == Some(7_000_000))
        .await
        .is_ok();
    on_menu(app.handle(), "limit:off");
    let removed = limits.wait_for(|seen| seen.current.is_none()).await.is_ok();

    assert_eq!((set, removed), (true, true));
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn choosing_custom_in_the_tray_menu_opens_the_speed_limit_window() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let (sender, mut created) = mpsc::unbounded_channel();
    app.listen_any("tauri://window-created", move |event| {
        drop(sender.send(event.payload().to_owned()));
    });

    on_menu(app.handle(), "limit-custom");
    created.recv().await.expect("a window was created");

    assert!(app.get_webview_window(limit_window::LABEL).is_some());
}
