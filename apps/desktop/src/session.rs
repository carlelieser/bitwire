//! The one engine session every window shares, and the commands that use it.

use std::sync::Arc;

use bw_rpc_client::Client;
use serde::Serialize;
use serde_json::Value;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tokio::sync::Mutex;

use crate::call_failure::Rejection;
use crate::link::{self, EngineInfo, Failure, Folders};
use crate::tray::{self, Tray, face::Link};
use crate::update;
use crate::{clipboard, crash_reports, notify, settings_file};

mod calls;
mod change;
mod learning;
mod slot;
mod stopping;

pub use calls::{call, request, settings};
pub use change::SessionInfo;
use change::{Change, announce};
pub use learning::settings_learned;
pub use slot::{Held, OnClient, Slot};
pub use stopping::{LinkStop, StopEngine, Stopping};
use stopping::stop_engine;

use learning::learn_settings;

/// Each engine notification, as `{ method, params }`.
const ENGINE_EVENT: &str = "engine-event";
const NO_FOLDERS: &str = "Bitwire can't find its folders.";

pub struct Connection {
    /// Where the engine keeps its data and settings.
    folders: Option<Folders>,
    session: Slot<Session>,
    /// The engine process this shell started, kept past its session so its
    /// exit is collected once it stops.
    engine: Mutex<Option<link::Started>>,
    stopper: Box<dyn StopEngine>,
}

impl Connection {
    /// The engine of `folders`; none when the system gives the person no such folders.
    pub fn new(folders: Option<Folders>) -> Self {
        Self::stopped_by(folders, Box::new(LinkStop))
    }

    /// As [`Connection::new`], with the engine stopped by `stopper`.
    pub fn stopped_by(folders: Option<Folders>, stopper: Box<dyn StopEngine>) -> Self {
        Self {
            folders,
            session: Slot::default(),
            engine: Mutex::default(),
            stopper,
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
        if let Some(learning) = &self.learning {
            learning.abort();
        }
    }
}

/// Joins the session, opening it for the first window that asks.
#[tauri::command]
pub async fn engine_connect<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, Connection>,
) -> Result<SessionInfo, Failure> {
    let mut session = state.session.lock().await;
    if let Some(open) = &*session {
        return Ok(SessionInfo {
            info: open.info.clone(),
            generation: state.session.generation(),
        });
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
pub async fn engine_restart<R: Runtime>(app: AppHandle<R>) -> Result<SessionInfo, Failure> {
    restart(&app).await
}

pub async fn restart<R: Runtime>(app: &AppHandle<R>) -> Result<SessionInfo, Failure> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    // A failed stop keeps the session, its generation and its calls (§10.1).
    stop_engine(app).await?;
    announce(app, Change::Restarting);
    drop(session.take());
    let restarted = open(app, &mut session).await;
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
    info: SessionInfo,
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
/// only when that failed, with the engine running again. The session is
/// given up only once the engine was seen to stop: with nothing to install,
/// or a stop that failed, its session, its generation and the calls out on
/// it stay (ARCHITECTURE §10.1).
pub async fn update<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    let data_dir = connection.folders()?.data;
    let Some(package) = update::take_kept(app, &data_dir)? else {
        return Ok(());
    };
    stop_engine(app).await.map_err(|cause| update::failed(app, cause))?;
    announce(app, Change::Restarting);
    drop(session.take());
    let installed = update::install_taken(app, package).await;
    if let Err(failure) = open(app, &mut session).await {
        announce(app, Change::Failed { failure });
    }
    installed
}

/// Stops the engine, which saves its work first, then ends its session; a
/// failed stop keeps the session (§10.1).
pub async fn stop<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    stop_engine(app).await?;
    close(app, &mut session);
    Ok(())
}

/// The window words a failure from its values (FEATURES §5 "Engine errors").
#[tauri::command]
pub async fn engine_call<R: Runtime>(
    app: AppHandle<R>,
    method: String,
    params: Value,
) -> Result<Value, Rejection> {
    calls::window_request(&app, &method, params).await
}

pub fn folders() -> Result<Folders, String> {
    Folders::per_user().ok_or_else(|| NO_FOLDERS.to_owned())
}

pub fn data_dir() -> Result<std::path::PathBuf, String> {
    link::data_dir().ok_or_else(|| "Bitwire can't find a folder for its data.".to_owned())
}

async fn open<R: Runtime>(
    app: &AppHandle<R>,
    session: &mut Held<'_, Session>,
) -> Result<SessionInfo, Failure> {
    let folders = app.state::<Connection>().folders()?;
    let data_dir = folders.data.clone();
    let (client, info, engine) = link::open_owned(&folders, &link::engine_binary()).await?;
    let events = link::open_events(&data_dir).await?;
    *app.state::<Connection>().engine.lock().await = engine;
    let opened = Session {
        client: Arc::new(client),
        info: info.clone(),
        events: tauri::async_runtime::spawn(forward(app.clone(), events)),
        tray: tauri::async_runtime::spawn(tray::follow(app.clone(), data_dir)),
        // It asks once this session is in its slot.
        learning: Some(tauri::async_runtime::spawn(learn_settings(app.clone()))),
    };
    let joined = session
        .open(opened, |generation| {
            let joined = SessionInfo { info, generation };
            announce(app, Change::Connected { info: joined.clone() });
            joined
        })
        .await;
    notify::on_engine_connected(app);
    Ok(joined)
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

fn close<R: Runtime>(app: &AppHandle<R>, session: &mut Held<'_, Session>) {
    if session.take().is_some() {
        announce(app, Change::Stopped);
    }
}
