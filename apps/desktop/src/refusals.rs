//! Files a start was given which weren't opened (network files, empty lists,
//! paths not valid as text), held until a visible window tells the person.
//! Names are shown only, never logged; unreadable paths are only counted.

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Emitter, Manager, Runtime};

pub const START_REFUSED: &str = "start-refused";

pub const START_EMPTY: &str = "start-empty";

pub const START_ELSEWHERE: &str = "start-elsewhere";

pub const START_NOT_UNICODE: &str = "start-not-unicode";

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

    pub fn take(&self) -> Vec<String> {
        self.other_host.take()
    }

    pub fn push_empty(&self, names: Vec<String>) {
        self.empty.push(names);
    }

    pub fn take_empty(&self) -> Vec<String> {
        self.empty.take()
    }

    pub fn push_elsewhere(&self, names: Vec<String>) {
        self.elsewhere.push(names);
    }

    pub fn take_elsewhere(&self) -> Vec<String> {
        self.elsewhere.take()
    }

    pub fn push_not_unicode(&self, count: usize) {
        self.not_unicode.push([count]);
    }

    pub fn take_not_unicode(&self) -> Vec<usize> {
        self.not_unicode.take()
    }
}

/// A page takes the names only while shown, so a loading, hidden or minimized
/// window leaves them waiting.
pub fn tell<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) -> tauri::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    app.state::<Refusals>().push(names);
    app.emit_to(window, START_REFUSED, ())
}

pub fn tell_empty<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) -> tauri::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    app.state::<Refusals>().push_empty(names);
    app.emit_to(window, START_EMPTY, ())
}

pub fn tell_elsewhere<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) -> tauri::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    app.state::<Refusals>().push_elsewhere(names);
    app.emit_to(window, START_ELSEWHERE, ())
}

pub fn tell_not_unicode<R: Runtime>(app: &AppHandle<R>, count: usize, window: &str) -> tauri::Result<()> {
    if count == 0 {
        return Ok(());
    }
    app.state::<Refusals>().push_not_unicode(count);
    app.emit_to(window, START_NOT_UNICODE, ())
}

#[tauri::command]
pub fn take_start_refusals(app: AppHandle) -> Vec<String> {
    app.state::<Refusals>().take()
}

#[tauri::command]
pub fn take_start_empty(app: AppHandle) -> Vec<String> {
    app.state::<Refusals>().take_empty()
}

#[tauri::command]
pub fn take_start_elsewhere(app: AppHandle) -> Vec<String> {
    app.state::<Refusals>().take_elsewhere()
}

#[tauri::command]
pub fn take_start_not_unicode(app: AppHandle) -> Vec<usize> {
    app.state::<Refusals>().take_not_unicode()
}
