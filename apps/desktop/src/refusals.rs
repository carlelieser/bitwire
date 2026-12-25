//! The files a start was given on another host, which Bitwire didn't open
//! (FEATURES F-1.3): their names wait for the main window, which tells the
//! person about each. A name is the file's own last component, shown to the
//! person only and never written to a log line.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::window as main_window;

/// What the shell tells the main window when names are waiting.
pub const START_REFUSED: &str = "start-refused";

/// The names not yet taken by the main window.
#[derive(Default)]
pub struct Refusals(Mutex<Vec<String>>);

impl Refusals {
    fn names(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, names: Vec<String>) {
        self.names().extend(names);
    }

    /// Every name waiting; none waits after.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.names())
    }
}

/// Keeps `names` for the main window and tells it, so a page that is up
/// takes them now and one still loading takes them as it starts.
pub fn tell<R: Runtime>(app: &AppHandle<R>, names: Vec<String>) -> tauri::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    app.state::<Refusals>().push(names);
    app.emit_to(main_window::MAIN, START_REFUSED, ())
}

/// The names waiting, for the main window that shows them.
#[tauri::command]
pub fn take_start_refusals(app: AppHandle) -> Vec<String> {
    app.state::<Refusals>().take()
}
