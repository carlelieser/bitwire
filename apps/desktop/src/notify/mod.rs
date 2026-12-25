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
pub mod desk;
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
#[cfg(target_os = "macos")]
pub mod requests;
mod settings;
pub mod shown;
pub mod toast;
pub mod unwind;
#[cfg(windows)]
mod windows;
pub mod wording;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bw_core::api::Request;
use bw_core::ports::ClockPort;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, Wry};

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

use crate::window;
use content::{Answer, Content, Kind, Notification, Switches};
use desk::Desk;
use held::BeforeEngine;
use notifier::Notifier;
use wording::AddedJob;

/// Tells the main window that the system refused a notification, with why.
const NOTIFICATION_REFUSED: &str = "notification-refused";
/// Tells the main window that notices wait for it to show them.
const NOTICES_WAITING: &str = "notices-waiting";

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

pub struct Alerts<R: Runtime = Wry> {
    desk: Arc<dyn Desk<R>>,
    notifier: Mutex<Notifier>,
    /// The jobs a notification asked the main window to show, until it takes them.
    shown_jobs: Mutex<Vec<String>>,
    /// What the system would not show and the person must hear, until the main window takes it.
    unshown_notices: Mutex<Vec<String>>,
    before_engine: Mutex<BeforeEngine>,
}

impl<R: Runtime> Alerts<R> {
    pub fn new(clock: Arc<dyn ClockPort>, desk: Arc<dyn Desk<R>>) -> Self {
        Self {
            desk,
            notifier: Mutex::new(Notifier::new(clock)),
            shown_jobs: Mutex::default(),
            unshown_notices: Mutex::default(),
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

    fn unshown_notices(&self) -> MutexGuard<'_, Vec<String>> {
        self.unshown_notices
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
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
pub fn stop<R: Runtime>(app: &AppHandle<R>) {
    app.state::<Alerts<R>>().desk.stop(app);
}

/// Follows the person's switches, and shows what waited for them.
pub fn apply_switches<R: Runtime>(app: &AppHandle<R>, switches: Switches) {
    let due = app.state::<Alerts<R>>().notifier().set_switches(switches);
    for prepared in due {
        show(app, prepared);
    }
}

/// Shows a notification for `kind`, unless the person switched it off.
pub fn post<R: Runtime>(app: &AppHandle<R>, kind: Kind, content: Content) {
    let notice = kind.must_reach().then(|| content.title.clone());
    let prepared = app.state::<Alerts<R>>().notifier().prepare(kind, content);
    match (prepared.transpose(), notice) {
        (Some(Err(cause)), Some(notice)) => {
            defer(app, notice);
            refused(app, None, &cause);
        }
        (Some(prepared), _) => show(app, prepared),
        (None, _) => {}
    }
}

/// `notice` waits for the main window, which shows it the next time it is
/// shown; a window that is shown now is told.
fn defer<R: Runtime>(app: &AppHandle<R>, notice: String) {
    app.state::<Alerts<R>>().unshown_notices().push(notice);
    // An emit fails only when the main window is gone.
    drop(app.emit_to(window::MAIN, NOTICES_WAITING, ()));
}

fn show<R: Runtime>(app: &AppHandle<R>, prepared: Result<Notification, String>) {
    match prepared {
        Ok(notification) => app.state::<Alerts<R>>().desk.show(app, notification),
        Err(cause) => refused(app, None, &cause),
    }
}

/// What shows the notifications, as a refusal's log line names it.
const BACKEND: &str = if cfg!(target_os = "macos") {
    "the notification center"
} else if cfg!(windows) {
    "Windows"
} else {
    "the notification server"
};

/// The system refused to show notification `id` (or none could be made), with why; a desk reports it here.
pub fn refused<R: Runtime>(app: &AppHandle<R>, id: Option<&str>, cause: &str) {
    // The cause can quote the notification, which names a job.
    crate::logged::failed("a notification was refused", crate::logged::Why::Said(BACKEND));
    let unshown = id.and_then(|id| app.state::<Alerts<R>>().notifier().unreached(id));
    if let Some(notice) = unshown {
        defer(app, notice);
    }
    if app.state::<Alerts<R>>().notifier().refused(id) {
        // An emit fails only when the main window is gone.
        drop(app.emit_to(window::MAIN, NOTIFICATION_REFUSED, cause));
    }
}

/// The person answered a notification, as the system tells it; from any thread.
pub fn answer<R: Runtime>(app: &AppHandle<R>, heard: &Answer) {
    let alerts = app.state::<Alerts<R>>();
    let Some(effect) = alerts.notifier().respond(heard) else {
        return;
    };
    if let Some(effect) = alerts.before_engine().pass(effect) {
        alerts.desk.run(app, effect);
    }
}

/// The run connected to the engine: what notifications asked of it meanwhile is done now.
pub fn on_engine_connected<R: Runtime>(app: &AppHandle<R>) {
    let alerts = app.state::<Alerts<R>>();
    let due = alerts.before_engine().connected();
    for effect in due {
        alerts.desk.run(app, effect);
    }
}

/// Notifies of a job that finished or failed while nobody looks.
pub fn on_engine_event<R: Runtime>(app: &AppHandle<R>, event: &Request) {
    if let Some((kind, content)) = alerts::job_alert(event, || window::is_main_attended(app)) {
        post(app, kind, content);
    }
}

/// The add window added these jobs; it opens only while the main window is
/// hidden, so the person hears of them by notification, if they switched that
/// on, and of the `notice` it words about the rows left out, always.
#[tauri::command]
pub fn notify_added(app: AppHandle, jobs: Vec<AddedJob>, notice: Option<String>) {
    announce_added(&app, &jobs, notice.as_deref());
}

/// Notifies of the jobs an add made, and apart from them of its `notice`: that
/// something was not added is no "added" notification, so its switch does not
/// silence it.
pub fn announce_added<R: Runtime>(app: &AppHandle<R>, jobs: &[AddedJob], notice: Option<&str>) {
    if !jobs.is_empty() {
        post(app, Kind::Added, wording::added(jobs));
    }
    if let Some(notice) = notice {
        post(app, Kind::NotAdded, wording::not_added(notice));
    }
}

/// The notices the system would not show, once.
pub fn take_notices<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    std::mem::take(&mut *app.state::<Alerts<R>>().unshown_notices())
}

/// The notices for the main window to show as toasts, once.
#[tauri::command]
pub fn take_unshown_notices(app: AppHandle) -> Vec<String> {
    take_notices(&app)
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
