//! What choosing a menu item does.

use std::path::PathBuf;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::face::Action;
use super::{Tray, menu};
use crate::{add, complaint, job_file, limit_window, session, settings_window, window};

/// Asks the main window to select the job with this id.
const SHOW_JOB: &str = "show-job";
/// Asks the main window to open the sidebar view with this key.
const SHOW_VIEW: &str = "show-view";

/// Handles the tray menu and the macOS app menu.
pub fn on_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let Some(action) = menu::parse(id) else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(cause) = act(&app, action).await {
            complaint::show(&app, &cause);
        }
    });
}

async fn act<R: Runtime>(app: &AppHandle<R>, action: Action) -> Result<(), String> {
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
            add::open(app, "").map_err(|error| format!("Bitwire can't open the add dialog: {error}."))?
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
        Action::SetLimit(limit) => set_limit(app, limit).await?,
        Action::CustomLimit => limit_window::open(app)
            .map_err(|error| format!("Bitwire can't open the speed limit window: {error}."))?,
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

fn tell<R: Runtime>(app: &AppHandle<R>, event: &str, detail: &str) -> Result<(), String> {
    app.emit_to(window::MAIN, event, detail)
        .map_err(|error| format!("Bitwire can't reach its window: {error}."))
}

fn existing_file<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<PathBuf, String> {
    let job = app
        .state::<Tray>()
        .finished(id)
        .ok_or("That download is no longer in the list.")?;
    job_file::existing(&job)
}

/// The menu has checked the item already; the tray looks again either way, so
/// the check shows what the engine did.
async fn set_limit<R: Runtime>(app: &AppHandle<R>, limit: Option<u64>) -> Result<(), String> {
    let set = session::request(app, "engine.setLimits", json!({ "download": limit })).await;
    app.state::<Tray>().refresh();
    set.map(drop).map_err(Into::into)
}
