//! Start with default settings: the engine started without the
//! `config.toml` it refused (FEATURES §5 "Engine connection").

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::change::{Change, SessionInfo, announce};
use super::{Connection, numbered, open};
use crate::link::Failure;
use crate::settings_file;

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
