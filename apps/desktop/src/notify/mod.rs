//! OS notifications (FEATURES §5 "Feedback components"). The shell decides
//! and words them, since it keeps running while the main window is hidden:
//! jobs that finish or fail, links the clipboard monitor offers, and jobs
//! the add window added.

pub mod activation;
#[cfg(windows)]
mod activator;
pub mod alerts;
pub mod carried;
pub mod center;
pub mod content;
#[cfg(target_os = "macos")]
mod delegate;
mod effect;
#[cfg(windows)]
mod elevation;
pub mod held;
pub mod ids;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod notifier;
pub mod registration;
mod settings;
pub mod shown;
pub mod toast;
#[cfg(windows)]
mod windows;
pub mod wording;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bw_core::api::Request;
use bw_core::ports::ClockPort;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

use crate::window;
use content::{Answer, Content, Effect, Kind, Notification, Switches};
use held::BeforeEngine;
use notifier::Notifier;
use wording::AddedJob;

/// Tells the main window that the system refused a notification, with why.
const NOTIFICATION_REFUSED: &str = "notification-refused";

/// What the system lets Bitwire do.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Granted,
    Denied,
    /// The person was not asked yet.
    Unknown,
    /// The system does not tell an app (Linux).
    Unreported,
    /// Allowed, but answered only while on the screen: Bitwire runs as
    /// administrator on Windows, so it registers no activator for the Action Center.
    ScreenOnly,
}

pub struct Alerts {
    notifier: Mutex<Notifier>,
    /// The jobs a notification asked the main window to show, until it takes them.
    shown_jobs: Mutex<Vec<String>>,
    before_engine: Mutex<BeforeEngine>,
}

impl Alerts {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        Self {
            notifier: Mutex::new(Notifier::new(clock)),
            shown_jobs: Mutex::default(),
            before_engine: Mutex::default(),
        }
    }

    /// Nothing in it is left half changed.
    fn notifier(&self) -> MutexGuard<'_, Notifier> {
        self.notifier.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn shown_jobs(&self) -> MutexGuard<'_, Vec<String>> {
        self.shown_jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn before_engine(&self) -> MutexGuard<'_, BeforeEngine> {
        self.before_engine.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Readies the system's notifications: on Windows, registers the app for
/// them; on macOS, sets the delegate that hears every response. What an
/// earlier run left that no run can answer is removed.
pub fn start(app: &AppHandle) {
    platform::start(app);
}

/// Bitwire quits: what no later run can answer is removed (ARCHITECTURE §13).
pub fn stop(app: &AppHandle) {
    platform::stop(app);
}

/// Follows the person's switches, and shows what waited for them.
pub fn apply_switches(app: &AppHandle, switches: Switches) {
    let due = app.state::<Alerts>().notifier().set_switches(switches);
    for prepared in due {
        show(app, prepared);
    }
}

/// Shows a notification for `kind`, unless the person switched it off.
pub fn post(app: &AppHandle, kind: Kind, content: Content) {
    let prepared = app.state::<Alerts>().notifier().prepare(kind, content);
    if let Some(prepared) = prepared.transpose() {
        show(app, prepared);
    }
}

fn show(app: &AppHandle, prepared: Result<Notification, String>) {
    let notification = match prepared {
        Ok(notification) => notification,
        Err(cause) => return refused(app, None, &cause),
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(cause) = platform::show(&app, &notification).await {
            refused(&app, Some(&notification.id), &cause);
        }
    });
}

fn refused(app: &AppHandle, id: Option<&str>, cause: &str) {
    eprintln!("bitwire: a notification was refused: {cause}");
    if app.state::<Alerts>().notifier().refused(id) {
        // An emit fails only when the main window is gone.
        drop(app.emit_to(window::MAIN, NOTIFICATION_REFUSED, cause));
    }
}

/// The person answered a notification; from any thread.
fn answer(app: &AppHandle, heard: &Answer) {
    let alerts = app.state::<Alerts>();
    let Some(effect) = alerts.notifier().respond(heard) else {
        return;
    };
    if let Some(effect) = alerts.before_engine().pass(effect) {
        run(app, effect);
    }
}

/// The run connected to the engine: what notifications asked of it meanwhile is done now.
pub fn on_engine_connected(app: &AppHandle) {
    let due = app.state::<Alerts>().before_engine().connected();
    for effect in due {
        run(app, effect);
    }
}

fn run(app: &AppHandle, effect: Effect) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { effect::run(&app, &effect).await });
}

/// Notifies of a job that finished or failed while nobody looks.
pub fn on_engine_event(app: &AppHandle, event: &Request) {
    if let Some((kind, content)) = alerts::job_alert(event, || window::is_main_attended(app)) {
        post(app, kind, content);
    }
}

/// The add window added these jobs; it opens only while the main window is hidden.
#[tauri::command]
pub fn notify_added(app: AppHandle, jobs: Vec<AddedJob>) {
    if !jobs.is_empty() {
        post(&app, Kind::Added, wording::added(&jobs));
    }
}

/// The jobs a notification asked the main window to show, once; the window
/// takes them when it has a job list and whenever the shell says they wait.
#[tauri::command]
pub fn take_shown_jobs(app: AppHandle) -> Vec<String> {
    std::mem::take(&mut *app.state::<Alerts>().shown_jobs())
}

#[tauri::command]
pub async fn notification_permission(app: AppHandle) -> Result<Permission, String> {
    platform::permission(&app).await
}

#[tauri::command]
pub async fn open_notification_settings(app: AppHandle) -> Result<(), String> {
    settings::open(&app)
}
