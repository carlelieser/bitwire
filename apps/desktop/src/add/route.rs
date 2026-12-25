//! Which window shows the add dialog, and the text waiting for it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// The main window as the shell finds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainWindow {
    pub is_visible: bool,
    pub is_minimized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    /// A sheet attached to the main window.
    Sheet,
    /// A window of its own, for when the main window is hidden, minimized, or gone.
    Standalone,
}

pub fn destination(main: Option<MainWindow>) -> Destination {
    match main {
        Some(window) if window.is_visible && !window.is_minimized => Destination::Sheet,
        _ => Destination::Standalone,
    }
}

/// Text for the dialog that its window has not taken yet. A window that is
/// still loading takes it when it starts; an open one takes it when told.
#[derive(Default)]
pub struct Pending {
    sheet: Mutex<Vec<String>>,
    standalone: Mutex<Vec<String>>,
    /// The main window's dialog was asked for with no text before the
    /// window first showed, when its page may not have been listening.
    is_sheet_asked: AtomicBool,
}

impl Pending {
    fn queue(&self, destination: Destination) -> &Mutex<Vec<String>> {
        match destination {
            Destination::Sheet => &self.sheet,
            Destination::Standalone => &self.standalone,
        }
    }

    /// Adds `text` for the window that shows the dialog at `destination`.
    pub fn push(&self, destination: Destination, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        self.queue(destination)
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(text.trim().to_owned());
    }

    /// Remembers a request for the main window's dialog with no text.
    pub fn ask_for_sheet(&self) {
        self.is_sheet_asked.store(true, Ordering::Relaxed);
    }

    /// Whether the main window's dialog was asked for with no text; `false`
    /// after.
    pub fn take_sheet_ask(&self) -> bool {
        self.is_sheet_asked.swap(false, Ordering::Relaxed)
    }

    /// Everything waiting, one entry per line; the queue is empty after.
    pub fn take(&self, destination: Destination) -> String {
        let waiting = std::mem::take(
            &mut *self
                .queue(destination)
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        waiting.join("\n")
    }
}
