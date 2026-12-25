//! The files a start was given which Bitwire didn't open (FEATURES F-1.3):
//! those on another host, lists with no link in them, and files whose path
//! isn't valid text. They wait for a window the person can see, which tells
//! them about each: the add dialog's own window when the dialog opens there,
//! else the main window. A name is the file's own last component, shown to
//! the person only and never written to a log line; a file whose path isn't
//! valid text is only counted (P-151).

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Emitter, Manager, Runtime};

/// What the shell tells a window when names of files on another host wait.
pub const START_REFUSED: &str = "start-refused";

/// What the shell tells a window when names of empty lists wait.
pub const START_EMPTY: &str = "start-empty";

/// What the shell tells a window when names of lists whose every link names
/// a file not on this computer's own drives wait.
pub const START_ELSEWHERE: &str = "start-elsewhere";

/// What the shell tells a window when counts of files whose path isn't
/// valid text wait.
pub const START_NOT_UNICODE: &str = "start-not-unicode";

/// What no window has taken yet.
struct Held<T>(Mutex<Vec<T>>);

impl<T> Default for Held<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<T> Held<T> {
    fn held(&self) -> MutexGuard<'_, Vec<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, items: impl IntoIterator<Item = T>) {
        self.held().extend(items);
    }

    fn take(&self) -> Vec<T> {
        std::mem::take(&mut *self.held())
    }
}

/// What no window has taken yet: the names of files on another host and of
/// lists with no link, the names of lists whose every link is on another
/// host, and how many files of each start or drop had a path that isn't
/// valid text.
#[derive(Default)]
pub struct Refusals {
    other_host: Held<String>,
    empty: Held<String>,
    elsewhere: Held<String>,
    not_unicode: Held<usize>,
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

    pub fn push_elsewhere(&self, names: Vec<String>) {
        self.elsewhere.push(names);
    }

    /// Every name of a list whose every link is on another host waiting;
    /// none waits after.
    pub fn take_elsewhere(&self) -> Vec<String> {
        self.elsewhere.take()
    }

    /// One start's or drop's count, which the person is told in one toast.
    pub fn push_not_unicode(&self, count: usize) {
        self.not_unicode.push([count]);
    }

    /// Every count waiting, one per start or drop; none waits after.
    pub fn take_not_unicode(&self) -> Vec<usize> {
        self.not_unicode.take()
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

/// [`tell`], for the names of lists whose every link is on another host.
pub fn tell_elsewhere<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) -> tauri::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    app.state::<Refusals>().push_elsewhere(names);
    app.emit_to(window, START_ELSEWHERE, ())
}

/// [`tell`], for how many files of one start or drop had a path that isn't
/// valid text.
pub fn tell_not_unicode<R: Runtime>(app: &AppHandle<R>, count: usize, window: &str) -> tauri::Result<()> {
    if count == 0 {
        return Ok(());
    }
    app.state::<Refusals>().push_not_unicode(count);
    app.emit_to(window, START_NOT_UNICODE, ())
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

/// The names of the lists whose every link is on another host waiting, for
/// the window that shows them.
#[tauri::command]
pub fn take_start_elsewhere(app: AppHandle) -> Vec<String> {
    app.state::<Refusals>().take_elsewhere()
}

/// The counts of files whose path isn't valid text waiting, one per start
/// or drop, for the window that shows them.
#[tauri::command]
pub fn take_start_not_unicode(app: AppHandle) -> Vec<usize> {
    app.state::<Refusals>().take_not_unicode()
}
