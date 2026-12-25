//! The clipboard monitor runs in the shell, so a hidden main window does not stop it.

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

const CLIPBOARD_OFFER: &str = "clipboard-offer";
const CLIPBOARD_FAILED: &str = "clipboard-failed";

#[derive(Default)]
pub struct Watching {
    heard: Mutex<Heard>,
}

#[derive(Default)]
struct Heard {
    changes: u64,
    /// `None` while the monitor is off.
    extensions: Option<Vec<String>>,
}

pub fn watched_of(settings: &SettingsView) -> Option<Vec<String>> {
    settings
        .clipboard
        .enabled
        .then(|| settings.clipboard.extensions.clone())
}

impl Watching {
    pub fn changed(&self, watched: Option<Vec<String>>) {
        let mut heard = self.heard();
        heard.changes += 1;
        heard.extensions = watched;
    }

    pub fn changes(&self) -> u64 {
        self.heard().changes
    }

    /// A `settings.get` answer is older than any change that came since, and is dropped then.
    pub fn learned(&self, watched: Option<Vec<String>>, asked_after: u64) {
        let mut heard = self.heard();
        if heard.changes == asked_after {
            heard.extensions = watched;
        }
    }

    pub fn current(&self) -> Option<Vec<String>> {
        self.heard().extensions.clone()
    }

    /// Poisoning is ignored: nothing in it is left half changed.
    fn heard(&self) -> std::sync::MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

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

pub fn on_engine_event<R: Runtime>(app: &AppHandle<R>, event: &Request) {
    if event.method != "settings.changed" {
        return;
    }
    if let Ok(changed) = serde_json::from_value::<SettingsChangedEvent>(event.params.clone()) {
        app.state::<Watching>().changed(watched_of(&changed.settings));
    }
}

#[tauri::command]
pub async fn clipboard_access(system: State<'_, System>) -> Result<Access, String> {
    system.0.access().await
}
