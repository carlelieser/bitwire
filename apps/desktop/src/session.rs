//! The one engine session every window shares, and the commands that use it.

use bw_rpc_client::{Client, ClientError};
use serde::Serialize;
use serde_json::Value;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, MutexGuard};

use crate::link::{self, EngineInfo};

/// Each engine notification, as `{ method, params }`.
const ENGINE_EVENT: &str = "engine-event";
/// A [`Change`] of the session, told to every window.
const ENGINE_STATE: &str = "engine-state";

#[derive(Default)]
pub struct Connection {
    session: Mutex<Option<Session>>,
}

struct Session {
    client: Client,
    info: EngineInfo,
    /// Forwards engine notifications to the windows as `engine-event`.
    events: JoinHandle<()>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Change {
    Connected { info: EngineInfo },
    Restarting,
    Stopped,
    Failed { cause: String },
}

fn announce(app: &AppHandle, change: Change) {
    // An emit fails only when no window is left to hear it.
    drop(app.emit(ENGINE_STATE, change));
}

/// Joins the session, opening it for the first window that asks.
#[tauri::command]
pub async fn engine_connect(app: AppHandle, state: State<'_, Connection>) -> Result<EngineInfo, String> {
    let mut session = state.session.lock().await;
    if let Some(session) = &*session {
        return Ok(session.info.clone());
    }
    open(&app, &mut session).await
}

/// Stops the engine, if one runs, and starts it again.
#[tauri::command]
pub async fn engine_restart(app: AppHandle, state: State<'_, Connection>) -> Result<EngineInfo, String> {
    let mut session = state.session.lock().await;
    announce(&app, Change::Restarting);
    if let Some(previous) = session.take() {
        previous.events.abort();
    }
    let restarted = match link::stop(&data_dir()?).await {
        Ok(()) => open(&app, &mut session).await,
        Err(cause) => Err(cause),
    };
    if let Err(cause) = &restarted {
        announce(&app, Change::Failed { cause: cause.clone() });
    }
    restarted
}

#[tauri::command]
pub async fn engine_call(
    app: AppHandle,
    state: State<'_, Connection>,
    method: String,
    params: Value,
) -> Result<Value, String> {
    let mut session = state.session.lock().await;
    let open = session.as_mut().ok_or("Bitwire isn't connected to the engine.")?;
    match open.client.call(&method, params).await {
        Ok(result) => Ok(result),
        Err(error @ ClientError::Io(_)) => {
            close(&app, &mut session);
            Err(format!("The engine connection closed: {error}."))
        }
        Err(error) => Err(error.to_string()),
    }
}

fn data_dir() -> Result<std::path::PathBuf, String> {
    link::data_dir().ok_or_else(|| "Bitwire can't find a folder for its data.".to_owned())
}

async fn open(app: &AppHandle, session: &mut MutexGuard<'_, Option<Session>>) -> Result<EngineInfo, String> {
    let data_dir = data_dir()?;
    let (client, info) = link::open(&data_dir, &link::engine_binary()).await?;
    let events = link::open_events(&data_dir).await?;
    **session = Some(Session {
        client,
        info: info.clone(),
        events: tauri::async_runtime::spawn(forward(app.clone(), events)),
    });
    announce(app, Change::Connected { info: info.clone() });
    Ok(info)
}

/// Passes on notifications until the engine is gone, then ends the session.
/// Aborted when the session ends first.
async fn forward(app: AppHandle, events: Client) {
    let windows = app.clone();
    link::forward(events, move |notification| {
        drop(windows.emit(ENGINE_EVENT, notification));
    })
    .await;
    close(&app, &mut app.state::<Connection>().session.lock().await);
}

fn close(app: &AppHandle, session: &mut MutexGuard<'_, Option<Session>>) {
    if let Some(ended) = session.take() {
        announce(app, Change::Stopped);
        ended.events.abort();
    }
}
