//! Which window shows the add dialog, and the text waiting for it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;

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

/// Who offered text to the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The person: a drop, the tray, a notification. The window follows
    /// *Skip the add dialog*.
    Person,
    /// A start's arguments, which another program chose: the dialog always
    /// opens (FEATURES F-1.3).
    Start,
}

/// Text offered to the dialog, and by whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer<'a> {
    pub text: &'a str,
    pub origin: Origin,
}

impl<'a> Offer<'a> {
    pub fn by_person(text: &'a str) -> Self {
        Self {
            text,
            origin: Origin::Person,
        }
    }

    pub fn by_start(text: &'a str) -> Self {
        Self {
            text,
            origin: Origin::Start,
        }
    }
}

/// What waits for one window's dialog: the text, one entry per line, and
/// whether a start offered any of it, which the window always shows in the
/// dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    pub text: String,
    pub is_from_start: bool,
}

#[derive(Default)]
struct Queue {
    entries: Vec<String>,
    is_from_start: bool,
}

/// Text for the dialog that its window has not taken yet. A window that is
/// still loading takes it when it starts; an open one takes it when told.
#[derive(Default)]
pub struct Pending {
    sheet: Mutex<Queue>,
    standalone: Mutex<Queue>,
    /// The main window's dialog was asked for with no text before the
    /// window first showed, when its page may not have been listening.
    is_sheet_asked: AtomicBool,
}

impl Pending {
    fn queue(&self, destination: Destination) -> &Mutex<Queue> {
        match destination {
            Destination::Sheet => &self.sheet,
            Destination::Standalone => &self.standalone,
        }
    }

    /// Adds the offered text for the window that shows the dialog at
    /// `destination`.
    pub fn push(&self, destination: Destination, offer: &Offer<'_>) {
        if offer.text.trim().is_empty() {
            return;
        }
        let mut queue = self
            .queue(destination)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        queue.entries.push(offer.text.trim().to_owned());
        queue.is_from_start |= offer.origin == Origin::Start;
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

    /// Everything waiting; the queue is empty after.
    pub fn take(&self, destination: Destination) -> Waiting {
        let queue = std::mem::take(
            &mut *self
                .queue(destination)
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        Waiting {
            text: queue.entries.join("\n"),
            is_from_start: queue.is_from_start,
        }
    }
}
