//! Open and reveal a finished job's file, for the window and the tray.

use std::path::PathBuf;

use bw_core::api::job::{JobState, JobView};
use serde_json::json;
use tauri::{AppHandle, Runtime};
use tauri_plugin_opener::OpenerExt;

use crate::{session, tray::jobs};

/// The file of a finished job, if it is still there and still the job's:
/// another job's download may have replaced it.
pub fn existing(job: &JobView) -> Result<PathBuf, String> {
    let is_owned = job.state == JobState::Complete && !job.file_replaced;
    let file = jobs::file_of(job).filter(|file| is_owned && file.exists());
    file.ok_or_else(|| format!("\"{}\" was moved or deleted.", job.name))
}

pub fn open<R: Runtime>(app: &AppHandle<R>, file: PathBuf) -> Result<(), String> {
    app.opener()
        .open_path(file.display().to_string(), None::<&str>)
        .map_err(|error| cannot_open(&error))
}

pub fn reveal<R: Runtime>(app: &AppHandle<R>, file: PathBuf) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(file)
        .map_err(|error| cannot_open(&error))
}

fn cannot_open(error: &tauri_plugin_opener::Error) -> String {
    format!("Bitwire can't open the file: {error}.")
}

async fn file_of_job(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let view = session::request(app, "job.get", json!({ "id": id })).await?;
    file_of_view(id, view)
}

fn file_of_view(id: &str, view: serde_json::Value) -> Result<PathBuf, String> {
    let job: JobView = serde_json::from_value(view)
        .map_err(|error| format!("The engine's answer for download {id} makes no sense: {error}."))?;
    existing(&job)
}

/// The file of the finished job with this id; none when the engine has no such job any more.
pub async fn file_if_job(app: &AppHandle, id: &str) -> Result<Option<PathBuf>, String> {
    match session::request(app, "job.get", json!({ "id": id })).await {
        Ok(view) => file_of_view(id, view).map(Some),
        Err(failure) if failure.is_not_found() => Ok(None),
        Err(failure) => Err(failure.into()),
    }
}

/// Opens the file of the finished job with this id.
#[tauri::command]
pub async fn open_job_file(app: AppHandle, id: String) -> Result<(), String> {
    open(&app, file_of_job(&app, &id).await?)
}

/// Shows the file of the finished job with this id in the file manager.
#[tauri::command]
pub async fn reveal_job_file(app: AppHandle, id: String) -> Result<(), String> {
    reveal(&app, file_of_job(&app, &id).await?)
}
