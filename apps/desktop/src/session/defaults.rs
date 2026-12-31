//! Start with default settings, without the `config.toml` the engine refused
//! (FEATURES §5 "Engine connection", ARCHITECTURE §12.4, #462).

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::change::{Change, SessionInfo, announce};
use super::slot::Held;
use super::{Connection, Session, numbered, open};
use crate::link::Failure;
use crate::{logged, settings_file};

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DefaultStart {
    Started {
        info: SessionInfo,
        /// The name `config.toml` was set aside under.
        saved_as: String,
    },
    Skipped {
        reason: Skipped,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Skipped {
    /// Another window started the engine.
    Connected,
    NewerRefusal,
}

impl Skipped {
    pub(super) fn line(self) -> &'static str {
        match self {
            Self::Connected => "start_with_defaults_skipped {reason: connected}",
            Self::NewerRefusal => "start_with_defaults_skipped {reason: newer_refusal}",
        }
    }
}

/// `seen_generation` is the failed start the window shows; if that is stale,
/// the file and the session are left alone.
#[tauri::command]
pub async fn engine_start_with_default_settings<R: Runtime>(
    app: AppHandle<R>,
    seen_generation: u64,
) -> Result<DefaultStart, Failure> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    if let Some(reason) = skipped(&connection, &session, seen_generation) {
        logged::said(reason.line());
        return Ok(DefaultStart::Skipped { reason });
    }
    let folders = connection.folders()?;
    let aside = settings_file::set_aside(&folders.config, &folders.data, &settings_file::today())?;
    connection.current.start_again();
    announce(&app, Change::Restarting);
    match open(&app, &mut session).await {
        Ok(info) => Ok(DefaultStart::Started {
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

pub(super) fn skipped(
    connection: &Connection,
    session: &Held<'_, Session>,
    seen_generation: u64,
) -> Option<Skipped> {
    if session.is_some() {
        return Some(Skipped::Connected);
    }
    let failed = connection.current.failed();
    let is_seen = failed.is_some_and(|failed| failed.generation == seen_generation);
    (!is_seen).then_some(Skipped::NewerRefusal)
}
