//! What the wiring tests share: an app over Tauri's mock runtime, and a real
//! engine in a temporary folder.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::activation::{Activator, Line, Observed, WindowActivator};
use bitwire_desktop::link::{self, Folders};
use bitwire_desktop::notify::Alerts;
use bitwire_desktop::notify::content::{Effect, Notification};
use bitwire_desktop::notify::desk::Desk;
use bitwire_desktop::notify::refused;
use bitwire_desktop::session::{self, Connection, LinkStop, Starting, StopEngine};
use bitwire_desktop::{Dock, clipboard, crash_reports, tray::Tray, update::Updates};
use bw_engine::{Engine, EngineConfig, NoPolicy};
use serde_json::Value;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, AppHandle, Listener, Manager, WebviewWindow};
use tokio::sync::mpsc;

use crate::clock::ManualClock;

/// What the shell asked of the system.
#[derive(Default)]
pub struct Told {
    pub shown: Vec<Notification>,
    pub stops: usize,
    pub ran: Vec<Effect>,
}

#[derive(Default)]
pub struct FakeDesk {
    told: Mutex<Told>,
    refusal: Mutex<Option<String>>,
}

impl FakeDesk {
    pub fn told(&self) -> std::sync::MutexGuard<'_, Told> {
        self.told.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// From now on the system refuses every notification, with `cause`.
    pub fn refuse_with(&self, cause: &str) {
        *self.refusal.lock().unwrap_or_else(PoisonError::into_inner) = Some(cause.to_owned());
    }
}

impl Desk<MockRuntime> for FakeDesk {
    fn show(&self, app: &AppHandle<MockRuntime>, notification: Notification) {
        let refusal = self
            .refusal
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        match refusal {
            Some(cause) => refused(app, Some(&notification.id), &cause),
            None => self.told().shown.push(notification),
        }
    }

    fn stop(&self, _app: &AppHandle<MockRuntime>) {
        self.told().stops += 1;
    }

    fn run(&self, _app: &AppHandle<MockRuntime>, effect: Effect) {
        self.told().ran.push(effect);
    }
}

/// Brings no window forward: the mock runtime has none to raise.
struct StillWindows;

impl WindowActivator<MockRuntime> for StillWindows {
    fn focus(&self, _window: &WebviewWindow<MockRuntime>) -> tauri::Result<()> {
        Ok(())
    }

    fn present(&self, _window: &WebviewWindow<MockRuntime>, _token: Option<&str>) -> tauri::Result<()> {
        Ok(())
    }

    fn ask_for_attention(&self, _window: &WebviewWindow<MockRuntime>) -> tauri::Result<bool> {
        Ok(true)
    }

    fn stop_asking_for_attention(&self, _window: &WebviewWindow<MockRuntime>) -> tauri::Result<()> {
        Ok(())
    }

    fn observe(&self, _window: &WebviewWindow<MockRuntime>) -> Observed {
        Observed::Unknown
    }

    fn report(&self, _line: &Line) {}
}

/// The app's state as `run` manages it, over `desk`, for the engine in `data_dir`.
pub fn app(desk: &Arc<FakeDesk>, data_dir: &Path) -> App<MockRuntime> {
    app_stopped_by(desk, data_dir, Box::new(LinkStop))
}

/// As [`app`], with the engine stopped by `stopper`.
pub fn app_stopped_by(
    desk: &Arc<FakeDesk>,
    data_dir: &Path,
    stopper: Box<dyn StopEngine>,
) -> App<MockRuntime> {
    let folders = Some(Folders::in_data(data_dir.to_owned()));
    app_over(desk, Connection::stopped_by(folders, stopper))
}

/// As [`app`], with `connection` the engine connection.
pub fn app_over(desk: &Arc<FakeDesk>, connection: Connection) -> App<MockRuntime> {
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(connection);
    app.manage(Tray::default());
    app.manage(Dock::default());
    app.manage(Activator::new(
        Arc::new(StillWindows),
        Arc::new(ManualClock::new()),
    ));
    app.manage(Updates::default());
    app.manage(clipboard::Watching::default());
    app.manage(crash_reports::Keeping::default());
    let desk: Arc<dyn Desk<MockRuntime>> = Arc::clone(desk) as _;
    app.manage(Alerts::new(Arc::new(ManualClock::new()), desk));
    app
}

pub struct Running {
    pub engine: Engine,
    pub data_dir: std::path::PathBuf,
    pub _dir: tempfile::TempDir,
}

pub async fn engine() -> Running {
    engine_with(&[]).await
}

/// An engine started with `flags`, its `--set <key>=<value>` layer.
pub async fn engine_with(flags: &[(&str, &str)]) -> Running {
    let dir = tempfile::tempdir().expect("temp dir");
    Running {
        engine: engine_at(dir.path(), flags).await,
        data_dir: dir.path().join("data"),
        _dir: dir,
    }
}

/// A real engine for the data in `dir`'s `data` folder, downloading to its
/// `downloads` folder, started with `flags`, its `--set <key>=<value>` layer.
pub async fn engine_at(dir: &Path, flags: &[(&str, &str)]) -> Engine {
    let mut config = EngineConfig::for_data_dir(dir.join("data")).with_policy(Arc::new(NoPolicy));
    config.download_dir = dir.join("downloads");
    config.settings_flags = flags
        .iter()
        .map(|&(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    Engine::start(config).await.expect("engine")
}

/// A start that joins the engine already running and starts none.
pub fn join_running(folders: &Folders) -> Starting<'_> {
    Box::pin(async move {
        let (client, info, _) = link::open_owned(folders, Path::new("no-engine")).await?;
        Ok((client, info, None))
    })
}

pub async fn connect(app: &App<MockRuntime>) {
    let handle = app.handle().clone();
    session::engine_connect(handle, app.state::<Connection>())
        .await
        .expect("connected");
}

/// Each `engine-event` the windows are told, as `{ method, params }`.
pub fn engine_events(app: &App<MockRuntime>) -> mpsc::UnboundedReceiver<Value> {
    let (sender, events) = mpsc::unbounded_channel();
    app.listen_any("engine-event", move |event| {
        let told: Value = serde_json::from_str(event.payload()).expect("an engine event");
        drop(sender.send(told));
    });
    events
}

/// Waits for the windows to be told an engine event that `matches`.
pub async fn told_of(events: &mut mpsc::UnboundedReceiver<Value>, matches: impl Fn(&Value) -> bool) {
    while let Some(event) = events.recv().await {
        if matches(&event) {
            return;
        }
    }
    panic!("the engine events ended");
}
