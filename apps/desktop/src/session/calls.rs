//! The calls every window and the shell itself make on the shared session.

use bw_core::api::settings::SettingsView;
use bw_rpc_client::ClientError;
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
    let mut session = connection.session.lock().await;
    let open = session.as_mut().ok_or(CallFailure::NotConnected)?;
    let called = open.client.call(method, params).await;
    if let Err(ClientError::Io(_)) = &called {
        close(app, &mut session);
    }
    Ok(called?)
}
