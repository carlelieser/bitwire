//! The Bitwire window. The shell owns the engine connection; the web view
//! reaches the engine only through these commands, never the socket
//! (ARCHITECTURE §10.1).

pub mod link;

use bw_rpc_client::{Client, ClientError};
use serde_json::Value;
use tauri::Emitter;
use tauri::async_runtime::JoinHandle;
use tokio::sync::Mutex;

use crate::link::EngineInfo;

#[derive(Default)]
struct Connection {
    client: Mutex<Option<Client>>,
    /// Forwards engine notifications to the window as `engine-event`.
    events: Mutex<Option<JoinHandle<()>>>,
}

/// Each engine notification, as `{ method, params }`.
const ENGINE_EVENT: &str = "engine-event";
/// The event connection closed; the window should reconnect.
const ENGINE_EVENTS_CLOSED: &str = "engine-events-closed";

#[tauri::command]
async fn engine_connect(
    app: tauri::AppHandle,
    state: tauri::State<'_, Connection>,
) -> Result<EngineInfo, String> {
    let data_dir = link::data_dir().ok_or("Bitwire can't find a folder for its data.")?;
    let (client, info) = link::open(&data_dir, &link::engine_binary()).await?;
    let events = link::open_events(&data_dir).await?;
    *state.client.lock().await = Some(client);
    let forwarding = tauri::async_runtime::spawn(async move {
        let window = app.clone();
        // An emit fails only when the window is gone, and then nobody is listening.
        link::forward(events, move |notification| {
            drop(window.emit(ENGINE_EVENT, notification))
        })
        .await;
        drop(app.emit(ENGINE_EVENTS_CLOSED, ()));
    });
    if let Some(previous) = state.events.lock().await.replace(forwarding) {
        previous.abort();
    }
    Ok(info)
}

#[tauri::command]
async fn engine_call(
    state: tauri::State<'_, Connection>,
    method: String,
    params: Value,
) -> Result<Value, String> {
    let mut guard = state.client.lock().await;
    let client = guard.as_mut().ok_or("Bitwire isn't connected to the engine.")?;
    match client.call(&method, params).await {
        Ok(result) => Ok(result),
        Err(error @ ClientError::Io(_)) => {
            *guard = None;
            Err(format!("The engine connection closed: {error}."))
        }
        Err(error) => Err(error.to_string()),
    }
}

/// Opens the window and runs until it closes. The engine keeps running.
pub fn run() {
    tauri::Builder::default()
        .manage(Connection::default())
        .invoke_handler(tauri::generate_handler![engine_connect, engine_call])
        .run(tauri::generate_context!())
        .expect("the Bitwire window failed to start");
}
