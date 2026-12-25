//! The tray or menu bar icon, its menu, and Dock or taskbar progress
//! (FEATURES §5 "Tray and menu bar").

mod act;
pub mod built;
pub mod click;
pub mod face;
mod glyph;
mod inputs;
pub mod jobs;
pub mod limits;
mod menu;
pub mod plugins;
pub mod rate;
mod show;
pub mod text;
pub mod unseen;

use std::future::Future;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use bw_core::api::Request;
use bw_core::api::job::JobView;
use bw_core::ports::ClockPort;
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::{Notify, watch};

use crate::call_failure::CallFailure;
use crate::link::TokioClock;
use crate::logged::{self, Why};
use crate::{link, session, window};
pub use act::{Chosen, choose, on_menu};
pub(crate) use act::{show_job, show_view};
use face::{Engine, Face, Link, face};
use jobs::{Applied, Jobs};
use limits::Limits;

/// Menus and icons change at most this often.
const REFRESH: Duration = Duration::from_secs(1);
/// "12 min ago" goes stale even when nothing happens.
const AGING: Duration = Duration::from_secs(30);
/// Before reading the jobs again after that failed, or its stream ended.
pub const RETRY: Duration = Duration::from_secs(5);

pub struct Tray {
    known: Mutex<Known>,
    limits: watch::Sender<Limits>,
    changed: Notify,
    /// A change the person must see at once, such as the limit (P-123).
    urgent: Notify,
}

impl Default for Tray {
    fn default() -> Self {
        Self {
            known: Mutex::default(),
            limits: watch::channel(Limits::default()).0,
            changed: Notify::new(),
            urgent: Notify::new(),
        }
    }
}

#[derive(Default)]
struct Known {
    jobs: Jobs,
    link: Link,
    shows_speed: bool,
    store: Option<unseen::Store>,
    /// The sidebar view the main window last said it shows.
    shown_view: Option<String>,
    plugins: plugins::Listed,
}

impl Known {
    /// Writes the unseen failures when they changed.
    fn remember_unseen(&mut self) {
        let Some(store) = &mut self.store else { return };
        if let Err(error) = store.save_if_changed(self.jobs.unseen_ids()) {
            logged::failed("can't remember the unseen failures", Why::from(&error));
        }
    }
}

impl Tray {
    /// The engine session changed.
    pub fn set_link(&self, link: Link) {
        self.change(|known| known.link = link);
    }

    /// Whether macOS shows the speed beside the icon.
    pub fn show_speed(&self, is_shown: bool) {
        self.change(|known| known.shows_speed = is_shown);
    }

    /// The main window shows another sidebar view, named by its stored key.
    pub fn set_shown_view(&self, key: String) {
        self.change(|known| known.shown_view = Some(key));
    }

    /// The limits the **Speed limit** submenu shows, as the engine's settings change them.
    pub fn limits(&self) -> watch::Receiver<Limits> {
        self.limits.subscribe()
    }

    fn set_limits(&self, limits: Limits) {
        self.limits.send_replace(limits);
        self.refresh_now();
    }

    /// Takes in what an engine notification says of the limits.
    pub fn follow_limits(&self, event: &Request) {
        if self.limits.send_if_modified(|limits| limits.apply(event)) {
            self.refresh_now();
        }
    }

    /// Looks again, such as after the main window came forward.
    pub fn refresh(&self) {
        self.changed.notify_one();
    }

    /// Looks again without waiting for [`REFRESH`]: for the limit, which
    /// shows within 100 ms of the engine's word (P-123), and to set the
    /// checks right after a click, which a native item checks by itself.
    pub fn refresh_now(&self) {
        self.urgent.notify_one();
    }

    /// Returns when the tray should be drawn again: at once for an urgent
    /// change, else after [`REFRESH`] and a change, or [`AGING`].
    pub async fn next_look(&self) {
        let paced = async {
            tokio::time::sleep(REFRESH).await;
            // Running out of time is the signal to write the times anew.
            let _ = tokio::time::timeout(AGING, self.changed.notified()).await;
        };
        tokio::select! {
            () = self.urgent.notified() => {}
            () = paced => {}
        }
    }

    /// Whether a job has `input`, as far as the tray knows the jobs.
    pub fn has_input(&self, input: &str) -> bool {
        self.known().jobs.has_input(input)
    }

    /// What the tray shows at `now`, in Unix seconds, and whether the speed
    /// goes beside the icon; the main window being in focus lets failures count as seen.
    pub fn face_at(&self, is_focused: bool, now: i64) -> (Face, bool) {
        let mut known = self.known();
        if unseen::is_seen_now(is_focused, known.shown_view.as_deref()) {
            known.jobs.mark_seen();
        }
        known.remember_unseen();
        let limits = self.limits.borrow().clone();
        let engine = Engine {
            link: known.link,
            limits: &limits,
            plugins: &known.plugins,
        };
        (face(&known.jobs, &engine, now), known.shows_speed)
    }

    fn finished(&self, id: &str) -> Option<JobView> {
        self.known()
            .jobs
            .finished()
            .iter()
            .find(|job| job.id == id)
            .cloned()
    }

    fn change(&self, change: impl FnOnce(&mut Known)) {
        change(&mut self.known());
        self.refresh();
    }

    /// Nothing leaves these values half changed, so a panic elsewhere while
    /// they were held is no reason to stop.
    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Creates the icon and keeps it current until the app ends.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    restore_unseen(&app.state::<Tray>());
    let (first, _) = look(app);
    let mut shown = show::Shown::new(app, &first.menu)?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let (face, shows_speed) = look(&app);
            if shown.update(&app, &face, shows_speed).is_err() {
                logged::said("can't update the tray icon");
            }
            app.state::<Tray>().next_look().await;
        }
    });
    Ok(())
}

fn restore_unseen(tray: &Tray) {
    let Some(data_dir) = link::data_dir() else { return };
    let opened = unseen::Store::open_in(&data_dir);
    if let Some(kind) = opened.problem {
        logged::failed(
            "the unseen failures start empty, as their file can't be read",
            Why::Io(kind),
        );
    }
    if let Some(kind) = opened.unwritten {
        logged::failed("the unseen failures file can't be written anew", Why::Io(kind));
    }
    let mut known = tray.known();
    known.jobs.restore_unseen(opened.ids);
    known.store = Some(opened.store);
}

fn look(app: &AppHandle) -> (Face, bool) {
    app.state::<Tray>()
        .face_at(window::is_main_focused(app), unix_now())
}

fn unix_now() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(i64::MAX))
}

/// Follows the engine's jobs, on connections of its own so that it never
/// holds up the windows. Ends when the task is aborted.
pub async fn follow<R: Runtime>(app: AppHandle<R>, data_dir: PathBuf) {
    again_and_again(|| follow_once(&app, &data_dir), &TokioClock).await;
}

/// Runs `once` again [`RETRY`] after each end: a failure, which is logged,
/// or its stream ending, which may have missed events (A-2). Never ends.
pub async fn again_and_again<F>(mut once: impl FnMut() -> F, clock: &dyn ClockPort)
where
    F: Future<Output = Result<(), Failed>>,
{
    loop {
        if let Err((what, why)) = once().await {
            logged::failed(what, why);
        }
        clock.sleep(RETRY).await;
    }
}

// Which step failed, and why by the failure's kind: its text is for a
// person, and can name a job.
const UPDATES_UNOPENED: &str = "the tray can't open the engine's updates";
const JOBS_UNREAD: &str = "the tray can't load the downloads";
const SETTINGS_UNREAD: &str = "the tray can't read the engine's settings";

/// The step that failed, and why.
pub type Failed = (&'static str, Why);

fn failed(what: &'static str) -> impl FnOnce(CallFailure) -> Failed {
    move |failure| (what, Why::from(&failure))
}

/// Returns once the engine closes the connection.
async fn follow_once<R: Runtime>(app: &AppHandle<R>, data_dir: &std::path::Path) -> Result<(), Failed> {
    let tray = app.state::<Tray>();
    // Listening first, so nothing that happens during the load is missed.
    // Its failure is a sentence for the window, which can quote the engine.
    let unopened = (UPDATES_UNOPENED, Why::Said("the engine did not answer"));
    let mut events = link::open_events(data_dir).await.map_err(|_| unopened)?;
    let loaded = link::all_jobs(data_dir).await.map_err(failed(JOBS_UNREAD))?;
    tray.change(|known| known.jobs.load(loaded));
    tray.set_limits(Limits::of(
        &session::settings(app).await.map_err(failed(SETTINGS_UNREAD))?,
    ));
    while let Ok(event) = events.notification().await {
        tray.follow_limits(&event);
        let mut applied = Applied::Done;
        tray.change(|known| applied = known.jobs.apply(&event));
        if applied == Applied::Reload {
            let loaded = link::all_jobs(data_dir).await.map_err(failed(JOBS_UNREAD))?;
            tray.change(|known| known.jobs.load(loaded));
            tray.set_limits(Limits::of(
                &session::settings(app).await.map_err(failed(SETTINGS_UNREAD))?,
            ));
        }
    }
    Ok(())
}
