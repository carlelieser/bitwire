//! The files a start was given on another host, which Bitwire didn't open
//! (FEATURES F-1.3): their names wait for a window the person can see, which
//! tells them about each: the add dialog's own window when the dialog opens
//! there, else the main window. A name is the file's own last component,
//! shown to the person only and never written to a log line.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager, Runtime};

/// What the shell tells a window when names are waiting.
pub const START_REFUSED: &str = "start-refused";

/// The names no window has taken yet.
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

/// Keeps `names` and tells the window labelled `window`. A page takes them
/// only while it is shown: when told, as it starts, or once it is shown, so
/// a window still loading, hidden or minimized leaves them waiting.
pub fn tell<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) -> tauri::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    app.state::<Refusals>().push(names);
    app.emit_to(window, START_REFUSED, ())
}

/// The names waiting, for the window that shows them.
#[tauri::command]
pub fn take_start_refusals(app: AppHandle) -> Vec<String> {
    app.state::<Refusals>().take()
}
