//! What an activated notification does.

use tauri::{AppHandle, Emitter};

use super::content::Effect;
use crate::{add, complaint, job_file, window};

/// Asks the main window to select these jobs.
const SHOW_JOBS: &str = "show-jobs";

pub async fn run(app: &AppHandle, effect: &Effect) {
    let done = match effect {
        Effect::ShowJobs { ids } => {
            window::show(app);
            app.emit_to(window::MAIN, SHOW_JOBS, ids)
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
