//! The calls every window and the shell itself make on the shared session.

use bw_core::api::settings::SettingsView;
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use super::{Change, Connection, announce};
use crate::call_failure::{CallFailure, Rejection};

/// Calls a method without parameters whose result does not matter.
pub async fn call<R: Runtime>(app: &AppHandle<R>, method: &str) -> Result<(), String> {
    Ok(request(app, method, Value::Null).await.map(drop)?)
}

/// The engine's settings; a failure as the call met it, so a log line can
/// name its kind and a window its sentence.
pub async fn settings<R: Runtime>(app: &AppHandle<R>) -> Result<SettingsView, CallFailure> {
    let settings = request(app, "settings.get", Value::Null).await?;
    serde_json::from_value(settings).map_err(|error| CallFailure::BadReply {
        cause: format!("the settings: {error}"),
    })
}

/// One call on the shared session; a connection that broke during it ends
/// the session.
pub async fn request<R: Runtime>(
    app: &AppHandle<R>,
    method: &str,
    params: Value,
) -> Result<Value, CallFailure> {
    window_request(app, method, params)
        .await
        .map_err(|rejection| rejection.failure)
}

/// As [`request`], its failure with the generation the call was sent on.
pub async fn window_request<R: Runtime>(
    app: &AppHandle<R>,
    method: &str,
    params: Value,
) -> Result<Value, Rejection> {
    let connection = app.state::<Connection>();
    let ended = |broken| {
        drop(broken);
        announce(app, Change::Stopped);
    };
    connection.session.call(method, params, ended).await
}
