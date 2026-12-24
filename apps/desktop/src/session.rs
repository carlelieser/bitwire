//! The one engine session every window shares, and the commands that use it.

use std::sync::Arc;

use bw_rpc_client::Client;
use serde::Serialize;
use serde_json::Value;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tokio::sync::{Mutex, MutexGuard};

use crate::call_failure::CallFailure;
use crate::link::{self, EngineInfo, Failure, Folders};
use crate::tray::{self, Tray, face::Link};
use crate::update;
use crate::{clipboard, crash_reports, notify, settings_file};

mod calls;
mod slot;

pub use calls::{call, request, settings};
pub use slot::{OnClient, Slot};

/// Each engine notification, as `{ method, params }`.
const ENGINE_EVENT: &str = "engine-event";
/// A [`Change`] of the session, told to every window.
const ENGINE_STATE: &str = "engine-state";
const NO_FOLDERS: &str = "Bitwire can't find its folders.";

pub struct Connection {
    /// Where the engine keeps its data and settings.
    folders: Option<Folders>,
    session: Slot<Session>,
    /// The engine process this shell started, kept past its session so its
    /// exit is collected once it stops.
    engine: Mutex<Option<link::Started>>,
}

impl Connection {
    /// The engine of `folders`; none when the system gives the person no such folders.
    pub fn new(folders: Option<Folders>) -> Self {
        Self {
            folders,
            session: Slot::default(),
            engine: Mutex::default(),
        }
    }

    fn folders(&self) -> Result<Folders, String> {
        self.folders.clone().ok_or_else(|| NO_FOLDERS.to_owned())
    }
}

struct Session {
    /// Shared with the calls in flight, which do not hold the session while
    /// they wait for their replies.
    client: Arc<Client>,
    info: EngineInfo,
    /// Forwards engine notifications to the windows as `engine-event`.
    events: JoinHandle<()>,
    /// Keeps the tray current.
    tray: JoinHandle<()>,
    /// The settings read connecting started, until [`settings_learned`]
    /// takes it.
    learning: Option<JoinHandle<()>>,
}

impl OnClient for Session {
    fn client(&self) -> &Arc<Client> {
        &self.client
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.events.abort();
        self.tray.abort();
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Change {
    Connected {
        info: EngineInfo,
    },
    Restarting,
    Stopped,
    Failed {
        #[serde(flatten)]
        failure: Failure,
    },
}

fn announce<R: Runtime>(app: &AppHandle<R>, change: Change) {
    app.state::<Tray>().set_link(match change {
        Change::Connected { .. } => Link::Connected,
        Change::Restarting => Link::Restarting,
        Change::Stopped | Change::Failed { .. } => Link::Stopped,
    });
    // An emit fails only when no window is left to hear it.
    drop(app.emit(ENGINE_STATE, change));
}

/// Joins the session, opening it for the first window that asks.
#[tauri::command]
pub async fn engine_connect<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, Connection>,
) -> Result<EngineInfo, Failure> {
    let mut session = state.session.lock().await;
    if let Some(session) = &*session {
        return Ok(session.info.clone());
    }
    // Before anything uses the engine it would replace. A failure shows as
    // the update's status; this version still works.
    drop(update::install_kept(&app, &state.folders()?.data).await);
    let opened = open(&app, &mut session).await;
    if opened.is_err() {
        // The window that asked hears the cause in the answer.
        app.state::<Tray>().set_link(Link::Stopped);
    }
    opened
}

/// Stops the engine, if one runs, and starts it again.
#[tauri::command]
pub async fn engine_restart<R: Runtime>(app: AppHandle<R>) -> Result<EngineInfo, Failure> {
    restart(&app).await
}

pub async fn restart<R: Runtime>(app: &AppHandle<R>) -> Result<EngineInfo, Failure> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    announce(app, Change::Restarting);
    drop(session.take());
    let restarted = match stop_engine(app).await {
        Ok(()) => open(app, &mut session).await,
        Err(cause) => Err(cause.into()),
    };
    if let Err(failure) = &restarted {
        announce(
            app,
            Change::Failed {
                failure: failure.clone(),
            },
        );
    }
    restarted
}

/// What the page needs once the engine runs on its default settings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultStart {
    info: EngineInfo,
    /// The name `config.toml` was given, in its own folder.
    saved_as: String,
}

/// Starts the engine without the `config.toml` it refused, which is set
/// aside under another name for this start and every one after it.
#[tauri::command]
pub async fn engine_start_with_default_settings<R: Runtime>(
    app: AppHandle<R>,
) -> Result<DefaultStart, Failure> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    let aside = settings_file::set_aside(&connection.folders()?.config, &settings_file::today())?;
    announce(&app, Change::Restarting);
    match open(&app, &mut session).await {
        Ok(info) => Ok(DefaultStart {
            info,
            saved_as: aside.saved_name(),
        }),
        Err(mut failure) => {
            if let Err(error) = aside.put_back() {
                failure.cause = format!("{} {error}", failure.cause);
            }
            announce(
                &app,
                Change::Failed {
                    failure: failure.clone(),
                },
            );
            Err(failure)
        }
    }
}

/// Installs the update that is ready and starts the app again. Comes back
/// only when that failed, with the engine running again.
pub async fn update<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    announce(app, Change::Restarting);
    drop(session.take());
    let installed = match connection.folders() {
        Ok(folders) => update::install_kept(app, &folders.data).await,
        Err(cause) => Err(cause),
    };
    if let Err(failure) = open(app, &mut session).await {
        announce(app, Change::Failed { failure });
    }
    installed
}

/// Stops the engine, which saves its work first.
pub async fn stop<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    close(app, &mut session);
    stop_engine(app).await
}

async fn stop_engine<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let connection = app.state::<Connection>();
    let data_dir = connection.folders()?.data;
    let mut engine = connection.engine.lock().await.take();
    let owned = engine.as_mut().map(|engine| engine as &mut dyn link::Owned);
    link::stop_owned(&data_dir, &link::engine_binary(), owned).await
}

/// The window words a failure from its values (FEATURES §5 "Engine errors").
#[tauri::command]
pub async fn engine_call<R: Runtime>(
    app: AppHandle<R>,
    method: String,
    params: Value,
) -> Result<Value, CallFailure> {
    request(&app, &method, params).await
}

pub fn folders() -> Result<Folders, String> {
    Folders::per_user().ok_or_else(|| NO_FOLDERS.to_owned())
}

pub fn data_dir() -> Result<std::path::PathBuf, String> {
    link::data_dir().ok_or_else(|| "Bitwire can't find a folder for its data.".to_owned())
}

async fn open<R: Runtime>(
    app: &AppHandle<R>,
    session: &mut MutexGuard<'_, Option<Session>>,
) -> Result<EngineInfo, Failure> {
    let folders = app.state::<Connection>().folders()?;
    let data_dir = folders.data.clone();
    let (client, info, engine) = link::open_owned(&folders, &link::engine_binary()).await?;
    let events = link::open_events(&data_dir).await?;
    *app.state::<Connection>().engine.lock().await = engine;
    **session = Some(Session {
        client: Arc::new(client),
        info: info.clone(),
        events: tauri::async_runtime::spawn(forward(app.clone(), events)),
        tray: tauri::async_runtime::spawn(tray::follow(app.clone(), data_dir)),
        // It asks once this session is in its slot.
        learning: Some(tauri::async_runtime::spawn(learn_settings(app.clone()))),
    });
    announce(app, Change::Connected { info: info.clone() });
    notify::on_engine_connected(app);
    Ok(info)
}

/// Waits for the settings read connecting started, which no event tells
/// the end of; false when the open session started none, or it was
/// waited for already.
pub async fn settings_learned<R: Runtime>(app: &AppHandle<R>) -> bool {
    let connection = app.state::<Connection>();
    let learning = {
        let mut session = connection.session.lock().await;
        session.as_mut().and_then(|open| open.learning.take())
    };
    match learning {
        Some(learning) => learning.await.is_ok(),
        None => false,
    }
}

/// The settings the shell itself follows, read once it connects;
/// `settings.changed` keeps them current.
async fn learn_settings<R: Runtime>(app: AppHandle<R>) {
    let asked_after = app.state::<clipboard::Watching>().changes();
    let crash_asked_after = app.state::<crash_reports::Keeping>().changes();
    match settings(&app).await {
        Ok(view) => {
            app.state::<clipboard::Watching>()
                .learned(clipboard::watched_of(&view), asked_after);
            app.state::<crash_reports::Keeping>()
                .learned(view.crash_reports, crash_asked_after);
        }
        Err(cause) => eprintln!("bitwire: can't read the engine's settings: {cause}"),
    }
}

/// Passes on notifications until the engine is gone, then ends the session.
/// The shell's own followers hear them first. Aborted when the session ends first.
async fn forward<R: Runtime>(app: AppHandle<R>, events: Client) {
    let windows = app.clone();
    link::forward(events, move |notification| {
        notify::on_engine_event(&windows, &notification);
        clipboard::on_engine_event(&windows, &notification);
        crash_reports::on_engine_event(&windows, &notification);
        drop(windows.emit(ENGINE_EVENT, notification));
    })
    .await;
    close(&app, &mut app.state::<Connection>().session.lock().await);
}

fn close<R: Runtime>(app: &AppHandle<R>, session: &mut MutexGuard<'_, Option<Session>>) {
    if session.take().is_some() {
        announce(app, Change::Stopped);
    }
}
