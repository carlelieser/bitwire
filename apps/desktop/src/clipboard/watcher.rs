//! A clipboard that has to be watched for changes (Linux): which watcher a
//! desktop gets, and keeping it running, started again on the look after
//! it failed.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The display server whose clipboard is watched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    Wayland,
    X11,
}

/// Wayland wherever it runs, and X11 only without it: X11 through XWayland
/// would read the clipboard in the background where the desktop does not allow it.
pub fn display_of(has_wayland: bool, has_x11: bool) -> Option<Display> {
    if has_wayland {
        return Some(Display::Wayland);
    }
    has_x11.then_some(Display::X11)
}

/// A watcher started on first use; a start or a use that fails leaves none,
/// so the next use starts one anew.
pub struct Restarting<W> {
    current: Mutex<Option<Arc<W>>>,
}

impl<W> Default for Restarting<W> {
    fn default() -> Self {
        Self {
            current: Mutex::new(None),
        }
    }
}

impl<W> Restarting<W> {
    /// The running watcher, or one `start` makes now.
    pub fn get(&self, start: impl FnOnce() -> Result<W, String>) -> Result<Arc<W>, String> {
        let mut current = self.current();
        if let Some(watcher) = &*current {
            return Ok(Arc::clone(watcher));
        }
        let started = Arc::new(start()?);
        *current = Some(Arc::clone(&started));
        Ok(started)
    }

    /// What `using` finds in the running watcher; when it fails, the watcher is stopped.
    pub fn with<T>(
        &self,
        start: impl FnOnce() -> Result<W, String>,
        using: impl FnOnce(&W) -> Result<T, String>,
    ) -> Result<T, String> {
        let watcher = self.get(start)?;
        using(&watcher).inspect_err(|_| self.stop())
    }

    pub fn stop(&self) {
        self.current().take();
    }

    /// Nothing in it is left half changed.
    fn current(&self) -> MutexGuard<'_, Option<Arc<W>>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
