//! What an activated notification does.

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager};

use super::Alerts;
use super::content::Effect;
use crate::activation::{Activation, Trigger};
use crate::{add, complaint, job_file, window};

/// Tells the main window that jobs wait for it to select them.
const SHOW_JOBS: &str = "show-jobs";

pub async fn run(app: &AppHandle, effect: &Effect) {
    let done = match effect {
        Effect::ShowJobs { ids } => {
            *app.state::<Alerts>().shown_jobs() = ids.clone();
            window::show(app, &Activation::by(Trigger::Notification));
            app.emit_to(window::MAIN, SHOW_JOBS, ())
                .map_err(|error| format!("Bitwire can't reach its window: {error}."))
        }
        Effect::OpenJob { id } => with_file(app, id, job_file::open).await,
        Effect::RevealJob { id } => with_file(app, id, job_file::reveal).await,
        Effect::Add { text } => add::window::open_in_main(
            app,
            &add::Offer::by_person(text),
            &Activation::by(Trigger::Notification),
        )
        .map_err(|error| format!("Bitwire can't open the add dialog: {error}.")),
    };
    if let Err(cause) = done {
        complaint::show(app, &cause, Trigger::Notification);
    }
}

/// Does `act` with the job's file; a job removed since only brings the main window forward.
async fn with_file(
    app: &AppHandle,
    id: &str,
    act: fn(&AppHandle, PathBuf) -> Result<(), String>,
) -> Result<(), String> {
    match job_file::file_if_job(app, id).await? {
        Some(file) => act(app, file),
        None => {
            window::show(app, &Activation::by(Trigger::Notification));
            Ok(())
        }
    }
}
