//! What the shell learns of the engine's settings once it connects.

use tauri::{AppHandle, Manager, Runtime};

use super::{Connection, settings};
use crate::{clipboard, crash_reports, logged};

/// Waits for the settings read connecting started, which no event tells
/// the end of; false when the open session started none, or it was
/// waited for already.
pub async fn settings_learned<R: Runtime>(app: &AppHandle<R>) -> bool {
    let connection = app.state::<Connection>();
    let learning = {
        let mut session = connection.session.lock().await;
        session.open_mut().and_then(|open| open.learning.take())
    };
    match learning {
        Some(learning) => learning.await.is_ok(),
        None => false,
    }
}

/// The settings the shell itself follows, read once it connects;
/// `settings.changed` keeps them current.
pub(super) async fn learn_settings<R: Runtime>(app: AppHandle<R>) {
    let asked_after = app.state::<clipboard::Watching>().changes();
    let crash_asked_after = app.state::<crash_reports::Keeping>().changes();
    match settings(&app).await {
        Ok(view) => {
            app.state::<clipboard::Watching>()
                .learned(clipboard::watched_of(&view), asked_after);
            app.state::<crash_reports::Keeping>()
                .learned(view.telemetry.crash_reports, crash_asked_after);
        }
        // By its kind: its text is for a person and can quote the engine's.
        Err(failure) => logged::failed("can't read the engine's settings", logged::Why::from(&failure)),
    }
}
