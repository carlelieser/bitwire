//! The files a start was given which Bitwire didn't open (FEATURES F-1.3):
//! those on another host, and lists with no link in them. Their names wait
//! for a window the person can see, which tells them about each: the add
//! dialog's own window when the dialog opens there, else the main window. A
//! name is the file's own last component, shown to the person only and
//! never written to a log line.

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Emitter, Manager, Runtime};

/// What the shell tells a window when names of files on another host wait.
pub const START_REFUSED: &str = "start-refused";

/// What the shell tells a window when names of empty lists wait.
pub const START_EMPTY: &str = "start-empty";

/// Names no window has taken yet.
#[derive(Default)]
struct Names(Mutex<Vec<String>>);

impl Names {
    fn names(&self) -> MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, names: Vec<String>) {
        self.names().extend(names);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.names())
    }
}

/// The names no window has taken yet: of files on another host, and of
/// lists with no link.
#[derive(Default)]
pub struct Refusals {
    other_host: Names,
    empty: Names,
}

impl Refusals {
    pub fn push(&self, names: Vec<String>) {
        self.other_host.push(names);
    }

    /// Every name of a file on another host waiting; none waits after.
    pub fn take(&self) -> Vec<String> {
        self.other_host.take()
    }

    pub fn push_empty(&self, names: Vec<String>) {
        self.empty.push(names);
    }

    /// Every name of a list with no link waiting; none waits after.
    pub fn take_empty(&self) -> Vec<String> {
        self.empty.take()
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

/// [`tell`], for the names of lists with no link.
pub fn tell_empty<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) -> tauri::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    app.state::<Refusals>().push_empty(names);
    app.emit_to(window, START_EMPTY, ())
}

/// The names waiting, for the window that shows them.
#[tauri::command]
pub fn take_start_refusals(app: AppHandle) -> Vec<String> {
    app.state::<Refusals>().take()
}

/// The names of the empty lists waiting, for the window that shows them.
#[tauri::command]
pub fn take_start_empty(app: AppHandle) -> Vec<String> {
    app.state::<Refusals>().take_empty()
}
