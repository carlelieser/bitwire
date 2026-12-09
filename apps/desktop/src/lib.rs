//! The Bitwire window. The shell owns the engine connection; the web view
//! reaches the engine only through these commands, never the socket
//! (ARCHITECTURE §10.1).

pub mod link;

use bw_rpc_client::{Client, ClientError};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::link::EngineInfo;

#[derive(Default)]
struct Connection {
    client: Mutex<Option<Client>>,
}

#[tauri::command]
async fn engine_connect(state: tauri::State<'_, Connection>) -> Result<EngineInfo, String> {
    let data_dir = link::data_dir().ok_or("Bitwire can't find a folder for its data.")?;
    let (client, info) = link::open(&data_dir, &link::engine_binary()).await?;
    *state.client.lock().await = Some(client);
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
