//! The clipboard monitor (FEATURES F-1.2), run by the shell for as long as
//! the app runs, so a hidden main window does not stop it: it follows the
//! engine's clipboard settings, offers in a toast through the main window
//! while the person looks at it, and by OS notification otherwise.

pub mod board;
pub mod busy;
pub mod changes;
pub mod guard;
pub mod ledger;
pub mod links;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod monitor;
pub mod selection;
pub mod watcher;
#[cfg(windows)]
mod windows;

use std::sync::{Arc, Mutex, PoisonError};

use bw_core::api::Request;
use bw_core::api::settings::{SettingsChangedEvent, SettingsView};
use bw_core::ports::ClockPort;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub use board::{Access, Board};
pub use links::CopiedLink;
use monitor::{Desk, Monitor, Offer, Way};

use crate::link::TokioClock;
use crate::notify::{self, content::Kind, wording};
use crate::tray::Tray;
use crate::window;

/// Asks the main window to offer these links in a toast.
const CLIPBOARD_OFFER: &str = "clipboard-offer";
/// Tells the main window why the clipboard can't be read.
const CLIPBOARD_FAILED: &str = "clipboard-failed";

/// The engine's clipboard settings, as the shell last heard them: the
/// extensions while the monitor is on.
#[derive(Default)]
pub struct Watching {
    heard: Mutex<Heard>,
}

#[derive(Default)]
struct Heard {
    /// How many `settings.changed` came so far.
    changes: u64,
    extensions: Option<Vec<String>>,
}

/// What the monitor watches for under `settings`; `None` while it is off.
pub fn watched_of(settings: &SettingsView) -> Option<Vec<String>> {
    settings
        .clipboard
        .enabled
        .then(|| settings.clipboard.extensions.clone())
}

impl Watching {
    /// A `settings.changed`, which is always the latest.
    pub fn changed(&self, watched: Option<Vec<String>>) {
        let mut heard = self.heard();
        heard.changes += 1;
        heard.extensions = watched;
    }

    /// How many changes came so far; what [`Self::learned`] is told.
    pub fn changes(&self) -> u64 {
        self.heard().changes
    }

    /// The answer to a `settings.get` sent after `asked_after` changes. It
    /// is older than any change that came since, and so left out then.
    pub fn learned(&self, watched: Option<Vec<String>>, asked_after: u64) {
        let mut heard = self.heard();
        if heard.changes == asked_after {
            heard.extensions = watched;
        }
    }

    pub fn current(&self) -> Option<Vec<String>> {
        self.heard().extensions.clone()
    }

    /// Nothing in it is left half changed.
    fn heard(&self) -> std::sync::MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The system clipboard, shared by the monitor and the settings window.
pub struct System(Arc<dyn Board>);

struct AppDesk(AppHandle);

impl Desk for AppDesk {
    fn watching(&self) -> Option<Vec<String>> {
        self.0.state::<Watching>().current()
    }

    fn is_focused(&self) -> bool {
        window::is_main_focused(&self.0)
    }

    fn is_attended(&self) -> bool {
        window::is_main_attended(&self.0)
    }

    fn is_job(&self, url: &str) -> bool {
        self.0.state::<Tray>().has_input(url)
    }

    fn offer(&self, offer: Offer) {
        match offer.way {
            // An emit fails only when the main window is gone.
            Way::Toast => drop(self.0.emit_to(window::MAIN, CLIPBOARD_OFFER, &offer.links)),
            Way::Notification => notify::post(&self.0, Kind::Clipboard, wording::copied_links(&offer.links)),
        }
    }

    fn failed(&self, cause: &str) {
        crate::logged::said("can't read the clipboard");
        drop(self.0.emit_to(window::MAIN, CLIPBOARD_FAILED, cause));
    }
}

/// Starts the monitor, which looks only while the setting is on.
pub fn start(app: &AppHandle) {
    let clock: Arc<dyn ClockPort> = Arc::new(TokioClock);
    let board = system(app, Arc::clone(&clock));
    app.manage(System(Arc::clone(&board)));
    let monitor = Monitor::new(board, clock);
    let desk = AppDesk(app.clone());
    tauri::async_runtime::spawn(async move { monitor.run(&desk).await });
}

#[cfg(target_os = "macos")]
fn system(_app: &AppHandle, _clock: Arc<dyn ClockPort>) -> Arc<dyn Board> {
    Arc::new(macos::Pasteboard)
}

#[cfg(windows)]
fn system(_app: &AppHandle, clock: Arc<dyn ClockPort>) -> Arc<dyn Board> {
    Arc::new(windows::Clipboard::new(clock))
}

#[cfg(target_os = "linux")]
fn system(app: &AppHandle, clock: Arc<dyn ClockPort>) -> Arc<dyn Board> {
    Arc::new(linux::Clipboard::new(app.clone(), clock))
}

/// Follows the engine's clipboard settings as they change.
pub fn on_engine_event<R: Runtime>(app: &AppHandle<R>, event: &Request) {
    if event.method != "settings.changed" {
        return;
    }
    if let Ok(changed) = serde_json::from_value::<SettingsChangedEvent>(event.params.clone()) {
        app.state::<Watching>().changed(watched_of(&changed.settings));
    }
}

/// What the system lets the monitor do, for the Settings switch.
#[tauri::command]
pub async fn clipboard_access(system: State<'_, System>) -> Result<Access, String> {
    system.0.access().await
}
