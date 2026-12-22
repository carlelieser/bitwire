//! The calls every window and the shell itself make on the shared session.

use std::sync::Arc;

use bw_core::api::settings::SettingsView;
use bw_rpc_client::{Client, ClientError};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use super::{Connection, close};
use crate::call_failure::CallFailure;

/// Calls a method without parameters whose result does not matter.
pub async fn call<R: Runtime>(app: &AppHandle<R>, method: &str) -> Result<(), String> {
    Ok(request(app, method, Value::Null).await.map(drop)?)
}

pub async fn settings<R: Runtime>(app: &AppHandle<R>) -> Result<SettingsView, String> {
    let settings = request(app, "settings.get", Value::Null).await?;
    serde_json::from_value(settings).map_err(|error| format!("The engine's settings make no sense: {error}."))
}

pub async fn request<R: Runtime>(
    app: &AppHandle<R>,
    method: &str,
    params: Value,
) -> Result<Value, CallFailure> {
    let connection = app.state::<Connection>();
    let client = {
        let session = connection.session.lock().await;
        let open = session.as_ref().ok_or(CallFailure::NotConnected)?;
        Arc::clone(&open.client)
    };
    // Waits without the session, so a slow call holds up no other window's.
    let called = client.call(method, params).await;
    if let Err(ClientError::Io(_)) = &called {
        close_broken(app, &client).await;
    }
    Ok(called?)
}

/// Ends the session whose connection broke, unless another has replaced it
/// while the call waited.
async fn close_broken<R: Runtime>(app: &AppHandle<R>, broken: &Arc<Client>) {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    let is_same = session
        .as_ref()
        .is_some_and(|open| Arc::ptr_eq(&open.client, broken));
    if is_same {
        close(app, &mut session);
    }
}
