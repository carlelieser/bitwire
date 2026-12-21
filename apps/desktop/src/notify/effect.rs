//! What an activated notification does.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::Effect;
use crate::{complaint, job_file, window};

/// Asks the main window to select these jobs.
const SHOW_JOBS: &str = "show-jobs";
/// Tells the main window which notification was activated, and by which button.
const NOTIFICATION_ACTIVATED: &str = "notification-activated";

#[derive(Clone, Serialize)]
struct Activation<'a> {
    id: &'a str,
    action: &'a str,
}

pub async fn run(app: &AppHandle, id: &str, action: &str, effect: &Effect) {
    let done = match effect {
        Effect::ShowJobs { ids } => {
            window::show(app);
            app.emit_to(window::MAIN, SHOW_JOBS, ids)
                .map_err(|error| format!("Bitwire can't reach its window: {error}."))
        }
        Effect::OpenJob { id } => job_file::open_job_file(app.clone(), id.clone()).await,
        Effect::RevealJob { id } => job_file::reveal_job_file(app.clone(), id.clone()).await,
        Effect::Report => app
            .emit_to(window::MAIN, NOTIFICATION_ACTIVATED, Activation { id, action })
            .map_err(|error| format!("Bitwire can't reach its window: {error}.")),
    };
    if let Err(cause) = done {
        complaint::show(app, &cause);
    }
}
