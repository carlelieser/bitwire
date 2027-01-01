use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager};

use super::Alerts;
use super::content::Effect;
use crate::activation::{Activation, Given, Trigger};
use crate::{add, complaint, job_file, window};

const SHOW_JOBS: &str = "show-jobs";

pub async fn run(app: &AppHandle, effect: &Effect, given: Given) {
    let activation = Activation::given(Trigger::Notification, given);
    let done = match effect {
        Effect::ShowJobs { ids } => {
            *app.state::<Alerts>().shown_jobs() = ids.clone();
            window::show(app, &activation);
            app.emit_to(window::MAIN, SHOW_JOBS, ())
                .map_err(|error| format!("Bitwire can't reach its window: {error}."))
        }
        Effect::OpenJob { id } => with_file(app, id, job_file::open, &activation).await,
        Effect::RevealJob { id } => with_file(app, id, job_file::reveal, &activation).await,
        Effect::Add { text } => add::window::open_in_main(app, &add::Offer::by_person(text), &activation)
            .map_err(|error| format!("Bitwire can't open the add dialog: {error}.")),
    };
    if let Err(cause) = done {
        complaint::show(app, &cause, Trigger::Notification);
    }
}

/// A job removed since only brings the main window forward.
async fn with_file(
    app: &AppHandle,
    id: &str,
    act: fn(&AppHandle, PathBuf) -> Result<(), String>,
    activation: &Activation,
) -> Result<(), String> {
    match job_file::file_if_job(app, id).await? {
        Some(file) => act(app, file),
        None => {
            window::show(app, activation);
            Ok(())
        }
    }
}
