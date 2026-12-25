//! The one engine session every window shares, and the commands that use it.

use std::sync::Arc;

use bw_rpc_client::Client;
use serde::Serialize;
use serde_json::Value;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Manager, Runtime, State};
use tokio::sync::Mutex;

use crate::call_failure::{CallFailure, Rejection};
use crate::link::{self, EngineInfo, Failure, Folders};
use crate::tray;
use crate::update::{self, Kept, KeptPackage, Updates};
use crate::{crash_reports, notify, settings_file};

mod calls;
mod change;
mod current;
pub mod events;
mod learning;
mod restarting;
mod slot;
mod stopping;

pub use calls::{call, request, settings};
use change::{Change, announce};
pub use change::{NotOpen, SessionInfo, StartFailed};
use current::Current;
pub use learning::settings_learned;
use restarting::Restarts;
pub use restarting::{restart, stop, update, update_from};
pub use slot::{Held, OnClient, Slot};
pub use stopping::{LinkStop, StopEngine, Stopping};

use learning::learn_settings;

const NO_FOLDERS: &str = "Bitwire can't find its folders.";

pub struct Connection {
    /// Where the engine keeps its data and settings.
    folders: Option<Folders>,
    session: Slot<Session>,
    /// The engine process this shell started, kept past its session so its
    /// exit is collected once it stops.
    engine: Mutex<Option<link::Started>>,
    stopper: Box<dyn StopEngine>,
    restarts: Restarts,
    /// What every window was last told of the session.
    current: Current,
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
            restarts: Restarts::default(),
            current: Current::default(),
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

/// Joins the session, opening it for the first window that asks. With none
/// open, a window is told the shell's state: while that is Start failed, no
/// start is tried, and a start that fails is told to every window once it
/// is Start failed (#433).
#[tauri::command]
pub async fn engine_connect<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, Connection>,
) -> Result<SessionInfo, NotOpen> {
    connect_from(&app, &state, &KeptPackage).await
}

/// As [`engine_connect`], opening the session after installing the update
/// `kept` keeps.
pub async fn connect_from<R: Runtime>(
    app: &AppHandle<R>,
    connection: &Connection,
    kept: &impl Kept<R>,
) -> Result<SessionInfo, NotOpen> {
    // The updates turn, then the session (`Updates::turn`). A check saving
    // a package or an install holds it: the kept update is theirs, and
    // connecting never waits on a download.
    let updates = app.state::<Updates>();
    let turn = updates.try_turn();
    let mut session = connection.session.lock().await;
    if let Some(open) = session.as_ref() {
        return Ok(session_info(connection, open));
    }
    if let Some(failed) = connection.current.failed() {
        return Err(NotOpen::Failed(failed));
    }
    if let Some(_turn) = turn {
        install_kept(app, connection, kept).await;
    }
    let started = open(app, &mut session).await;
    started.map_err(|failure| start_refused(app, connection, failure))
}

/// Installs the update `kept` keeps, before anything uses the engine it
/// would replace. A failure shows as the update's status; this version
/// still works.
async fn install_kept<R: Runtime>(app: &AppHandle<R>, connection: &Connection, kept: &impl Kept<R>) {
    // Without its folders the engine does not open either, and says why.
    if let Ok(folders) = connection.folders() {
        drop(update::install_kept(app, &folders.data, kept).await);
    }
}

/// What a window is told of a start that failed; Start failed is told to
/// every window.
fn start_refused<R: Runtime>(app: &AppHandle<R>, connection: &Connection, failure: Failure) -> NotOpen {
    let told = connection.current.start_failed(numbered(connection, failure));
    if let NotOpen::Failed(failed) = &told {
        announce(app, Change::Failed(failed.clone()));
    }
    told
}

/// Stops the engine, if one runs, and starts it again.
#[tauri::command]
pub async fn engine_restart<R: Runtime>(app: AppHandle<R>) -> Result<SessionInfo, Failure> {
    restart(&app).await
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
    let folders = connection.folders()?;
    let aside = settings_file::set_aside(&folders.config, &folders.data, &settings_file::today())?;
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
            announce(&app, Change::Failed(numbered(&connection, failure.clone())));
            Err(failure)
        }
    }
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
    let connection = app.state::<Connection>();
    let folders = connection.folders()?;
    let data_dir = folders.data.clone();
    let (client, info, engine) = link::open_owned(&folders, &link::engine_binary()).await?;
    let mut kept = connection.engine.lock().await;
    *kept = link::kept(kept.take(), engine);
    drop(kept);
    crash_reports::hold();
    let events = link::open_events(&data_dir).await?;
    let client = Arc::new(client);
    let windows = events::Windows::new(app.clone(), data_dir.clone());
    let opened = Session {
        client: Arc::clone(&client),
        info: info.clone(),
        events: tauri::async_runtime::spawn(events::forward(windows, events, client)),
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

/// The open session as a window joining is told of it.
fn joined(connection: &Connection, session: &Held<'_, Session>) -> Result<SessionInfo, Failure> {
    let open = session
        .as_ref()
        .ok_or_else(|| Failure::from(CallFailure::NotConnected.to_string()))?;
    Ok(session_info(connection, open))
}

fn session_info(connection: &Connection, open: &Session) -> SessionInfo {
    SessionInfo {
        info: open.info.clone(),
        generation: connection.session.generation(),
    }
}

/// Start failed for `failure`, with the generation of the last connection opened.
fn numbered(connection: &Connection, failure: Failure) -> StartFailed {
    StartFailed {
        failure,
        generation: connection.session.generation(),
    }
}

fn close<R: Runtime>(app: &AppHandle<R>, session: &mut Held<'_, Session>) {
    if session.take().is_some() {
        announce(app, Change::Stopped);
    }
}
