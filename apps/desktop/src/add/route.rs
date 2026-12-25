//! Which window shows the add dialog, and the text waiting for it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainWindow {
    pub is_visible: bool,
    pub is_minimized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    Sheet,
    /// For when the main window is hidden, minimized, or gone.
    Standalone,
}

pub fn destination(main: Option<MainWindow>) -> Destination {
    match main {
        Some(window) if window.is_visible && !window.is_minimized => Destination::Sheet,
        _ => Destination::Standalone,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Follows the *Skip the add dialog* setting.
    Person,
    /// Another program chose these arguments, so the dialog always opens.
    Start,
}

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

#[derive(Default)]
pub struct Pending {
    sheet: Mutex<Queue>,
    standalone: Mutex<Queue>,
    /// The dialog was asked for with no text before the main window first
    /// showed, when its page may not have been listening.
    is_sheet_asked: AtomicBool,
}

impl Pending {
    fn queue(&self, destination: Destination) -> &Mutex<Queue> {
        match destination {
            Destination::Sheet => &self.sheet,
            Destination::Standalone => &self.standalone,
        }
    }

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

    pub fn ask_for_sheet(&self) {
        self.is_sheet_asked.store(true, Ordering::Relaxed);
    }

    pub fn take_sheet_ask(&self) -> bool {
        self.is_sheet_asked.swap(false, Ordering::Relaxed)
    }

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
