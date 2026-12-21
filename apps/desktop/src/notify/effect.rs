//! What an activated notification does.

use tauri::{AppHandle, Emitter, Manager};

use super::Alerts;
use super::content::Effect;
use crate::{add, complaint, job_file, window};

/// Tells the main window that jobs wait for it to select them.
const SHOW_JOBS: &str = "show-jobs";

pub async fn run(app: &AppHandle, effect: &Effect) {
    let done = match effect {
        Effect::ShowJobs { ids } => {
            *app.state::<Alerts>().shown_jobs() = ids.clone();
            window::show(app);
            app.emit_to(window::MAIN, SHOW_JOBS, ())
                .map_err(|error| format!("Bitwire can't reach its window: {error}."))
        }
        Effect::OpenJob { id } => job_file::open_job_file(app.clone(), id.clone()).await,
        Effect::RevealJob { id } => job_file::reveal_job_file(app.clone(), id.clone()).await,
        Effect::Add { text } => add::window::open_in_main(app, text)
            .map_err(|error| format!("Bitwire can't open the add dialog: {error}.")),
    };
    if let Err(cause) = done {
        complaint::show(app, &cause);
    }
}
