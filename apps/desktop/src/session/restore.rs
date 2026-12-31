//! Restore backup: replaces the database with its newest pre-migration
//! copy and starts the engine again (#319).

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::change::{Change, SessionInfo, announce};
use super::defaults::skipped;
use super::{Connection, numbered, open};
use crate::link::Failure;
use crate::logged;

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RestoreStart {
    Started { info: SessionInfo },
    Skipped { reason: super::defaults::Skipped },
}

/// `seen_generation` is the failed start the window shows; if that is stale,
/// the database is left alone, as for default settings.
#[tauri::command]
pub async fn engine_restore_backup<R: Runtime>(
    app: AppHandle<R>,
    seen_generation: u64,
) -> Result<RestoreStart, Failure> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    if let Some(reason) = skipped(&connection, &session, seen_generation) {
        logged::said(reason.line());
        return Ok(RestoreStart::Skipped { reason });
    }
    let folders = connection.folders()?;
    let database = folders.data.join(bw_core::paths::DATABASE);
    if let Err(error) = bw_store_sqlite::restore_backup(&database) {
        return Err(Failure::from(format!("Restoring the backup failed: {error}")));
    }
    connection.current.start_again();
    announce(&app, Change::Restarting);
    match open(&app, &mut session).await {
        Ok(info) => Ok(RestoreStart::Started { info }),
        Err(failure) => {
            announce(&app, Change::Failed(numbered(&connection, failure.clone())));
            Err(failure)
        }
    }
}
