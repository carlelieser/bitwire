//! What choosing a menu item does.

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use super::face::Action;
use super::{Tray, menu};
use crate::{job_file, session, settings_window, window};

/// Asks the main window for the add dialog.
const ADD_DOWNLOAD: &str = "add-download";
/// Asks the main window to select the job with this id.
const SHOW_JOB: &str = "show-job";
/// Asks the main window to open the sidebar view with this key.
const SHOW_VIEW: &str = "show-view";

/// Handles the tray menu and the macOS app menu.
pub fn on_menu(app: &AppHandle, id: &str) {
    let Some(action) = menu::parse(id) else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(cause) = act(&app, action).await {
            complain(&app, &cause);
        }
    });
}

/// Says what went wrong over the main window, since a message of its own
/// would look like the system's.
fn complain(app: &AppHandle, cause: &str) {
    window::show(app);
    let message = app
        .dialog()
        .message(cause)
        .title("Bitwire")
        .kind(MessageDialogKind::Error);
    let message = match window::main(app) {
        Some(window) => message.parent(&window),
        None => message,
    };
    message.show(|_| ());
}

async fn act(app: &AppHandle, action: Action) -> Result<(), String> {
    match action {
        Action::Show => window::show(app),
        Action::ShowJob(id) => {
            window::show(app);
            tell(app, SHOW_JOB, &id)?;
        }
        Action::ShowView(key) => {
            window::show(app);
            tell(app, SHOW_VIEW, key)?;
        }
        Action::Add => {
            window::show(app);
            tell(app, ADD_DOWNLOAD, "")?;
        }
        Action::PauseAll => session::call(app, "engine.pauseAll").await?,
        Action::ResumeAll => session::call(app, "engine.resumeAll").await?,
        Action::OpenFile(id) => {
            job_file::open(app, existing_file(app, &id)?)?;
        }
        Action::RevealFile(id) => {
            job_file::reveal(app, existing_file(app, &id)?)?;
        }
        Action::Settings => settings_window::open(app)
            .map_err(|error| format!("Bitwire can't open the settings: {error}."))?,
        Action::RestartEngine => drop(session::restart(app).await?),
        Action::Quit => app.exit(0),
        Action::StopAndQuit => {
            session::call(app, "engine.pauseAll").await?;
            session::stop(app).await?;
            app.exit(0);
        }
    }
    Ok(())
}

fn tell(app: &AppHandle, event: &str, detail: &str) -> Result<(), String> {
    app.emit_to(window::MAIN, event, detail)
        .map_err(|error| format!("Bitwire can't reach its window: {error}."))
}

fn existing_file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let job = app
        .state::<Tray>()
        .finished(id)
        .ok_or("That download is no longer in the list.")?;
    job_file::existing(&job)
}
