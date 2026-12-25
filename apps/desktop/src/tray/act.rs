use std::path::PathBuf;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::face::Action;
use super::{Tray, menu};
use crate::activation::{Activation, Trigger};
use crate::setup_state::{self, Request};
use crate::{add, complaint, job_file, limit_window, session, settings_window, window};

const SHOW_JOB: &str = "show-job";
const SHOW_VIEW: &str = "show-view";
const PLUGIN_ACTION: &str = "plugin-action";

#[derive(Debug, PartialEq, Eq)]
pub enum Chosen {
    Done,
    Quit,
}

pub fn on_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let app = app.clone();
    let id = id.to_owned();
    tauri::async_runtime::spawn(async move {
        match choose(&app, &id).await {
            Ok(Chosen::Done) => {}
            Ok(Chosen::Quit) => app.exit(0),
            Err(cause) => complaint::show(&app, &cause, Trigger::Tray),
        }
    });
}

pub async fn choose<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<Chosen, String> {
    match menu::parse(id) {
        Some(action) => act(app, action).await,
        None => Ok(Chosen::Done),
    }
}

async fn act<R: Runtime>(app: &AppHandle<R>, action: Action) -> Result<Chosen, String> {
    match action {
        Action::Show => window::show(app, &Activation::by(Trigger::Tray)),
        Action::ShowJob(id) => unless_held(app, Request::ShowJob(id.clone()), || show_job(app, &id))?,
        Action::ShowView(key) => unless_held(app, Request::ShowView(key.to_owned()), || show_view(app, key))?,
        Action::Plugin(token) => forward(app, PLUGIN_ACTION, &token)?,
        Action::Add => add::open(app, &add::Offer::by_person(""), &Activation::by(Trigger::Tray))
            .map_err(|error| format!("Bitwire can't open the add dialog: {error}."))?,
        Action::PauseAll => session::call(app, "engine.pauseAll").await?,
        Action::ResumeAll => session::call(app, "engine.resumeAll").await?,
        Action::OpenFile(id) => {
            job_file::open(app, existing_file(app, &id)?)?;
        }
        Action::RevealFile(id) => {
            job_file::reveal(app, existing_file(app, &id)?)?;
        }
        Action::Settings => unless_held(app, Request::Settings, || {
            settings_window::open(app).map_err(|error| format!("Bitwire can't open the settings: {error}."))
        })?,
        Action::SetLimit(limit) => {
            unchecked_by_click(app);
            set_limit(app, limit).await?;
        }
        Action::CustomLimit => {
            unchecked_by_click(app);
            limit_window::open(app)
                .map_err(|error| format!("Bitwire can't open the speed limit window: {error}."))?;
        }
        Action::RestartEngine => drop(session::restart(app).await?),
        Action::Quit => return Ok(Chosen::Quit),
        Action::StopAndQuit => {
            session::call(app, "engine.pauseAll").await?;
            session::stop(app).await?;
            return Ok(Chosen::Quit);
        }
    }
    Ok(Chosen::Done)
}

/// The welcome flow, when open, keeps `request` for its end.
fn unless_held<R: Runtime>(
    app: &AppHandle<R>,
    request: Request,
    now: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if setup_state::hold(app, request, &Activation::by(Trigger::Tray)) {
        return Ok(());
    }
    now()
}

pub(crate) fn show_job<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<(), String> {
    forward(app, SHOW_JOB, id)
}

pub(crate) fn show_view<R: Runtime>(app: &AppHandle<R>, key: &str) -> Result<(), String> {
    forward(app, SHOW_VIEW, key)
}

fn forward<R: Runtime>(app: &AppHandle<R>, event: &str, detail: &str) -> Result<(), String> {
    window::show(app, &Activation::by(Trigger::Tray));
    tell(app, event, detail)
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

/// A native check item checks itself on a click, which would leave two checked.
fn unchecked_by_click<R: Runtime>(app: &AppHandle<R>) {
    app.state::<Tray>().refresh_now();
}

async fn set_limit<R: Runtime>(app: &AppHandle<R>, limit: Option<u64>) -> Result<(), String> {
    let set = session::request(app, "engine.setLimits", json!({ "download": limit })).await;
    app.state::<Tray>().refresh_now();
    set.map(drop).map_err(Into::into)
}
