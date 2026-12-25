//! Start with default settings: the engine started without the
//! `config.toml` it refused (FEATURES §5 "Engine connection"), only while
//! the failed start the window was showing is still the shell's state
//! (ARCHITECTURE §12.4, #462).

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::change::{Change, SessionInfo, announce};
use super::slot::Held;
use super::{Connection, Session, numbered, open};
use crate::link::Failure;
use crate::{logged, settings_file};

/// What came of a press of Start with default settings, told only to the
/// window that pressed it.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DefaultStart {
    /// The engine runs on its default settings.
    Started {
        info: SessionInfo,
        /// The name `config.toml` was given, in its own folder.
        saved_as: String,
    },
    /// Nothing was done: the failed start the window saw is no longer the
    /// shell's state.
    Skipped { reason: Skipped },
}

/// Why a press of Start with default settings did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Skipped {
    /// A session is open: another window started the engine.
    Connected,
    /// A newer state than the failed start the window saw, which every
    /// window was told.
    NewerRefusal,
}

impl Skipped {
    fn line(self) -> &'static str {
        match self {
            Self::Connected => "start_with_defaults_skipped {reason: connected}",
            Self::NewerRefusal => "start_with_defaults_skipped {reason: newer_refusal}",
        }
    }
}

/// Starts the engine without the `config.toml` it refused, which is set
/// aside under another name for this start and every one after it. The
/// window sends the generation of the failed start it shows; under the
/// start lock, a session already open or a newer state leaves the file and
/// the session alone.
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

/// Why the press must do nothing, if it must: a session is open, or the
/// shell's state is no longer the failed start of `seen_generation`.
fn skipped(connection: &Connection, session: &Held<'_, Session>, seen_generation: u64) -> Option<Skipped> {
    if session.is_some() {
        return Some(Skipped::Connected);
    }
    let failed = connection.current.failed();
    let is_seen = failed.is_some_and(|failed| failed.generation == seen_generation);
    (!is_seen).then_some(Skipped::NewerRefusal)
}
