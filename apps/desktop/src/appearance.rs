//! Holds this start's request for the main window until it first shows
//! (ARCHITECTURE §10.1).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;
use tauri::async_runtime::JoinHandle;

use crate::activation::Given;
use crate::launch::{self, Appearance};

/// How long to wait for the page to load, or for a tray host while hidden in
/// the tray, before showing the window anyway.
pub const SHOWING_PATIENCE: Duration = Duration::from_secs(10);

pub struct FirstAppearance {
    pending: Mutex<Option<Pending>>,
    clock: Arc<dyn ClockPort>,
    wait: Mutex<Option<JoinHandle<()>>>,
    deadline: Mutex<Option<Instant>>,
    is_page_loaded: AtomicBool,
}

pub(crate) struct Pending {
    pub(crate) is_hidden: bool,
    pub(crate) given: Given,
}

pub(crate) enum Asked {
    Nothing,
    Due,
    /// A hidden start now shows the window when it first can.
    Turned,
}

impl FirstAppearance {
    pub fn for_start(argv: &[String], given: Given, clock: Arc<dyn ClockPort>) -> Self {
        let is_hidden = launch::is_hidden_first_start(argv);
        Self {
            pending: Mutex::new(Some(Pending { is_hidden, given })),
            clock,
            wait: Mutex::new(None),
            deadline: Mutex::new(None),
            is_page_loaded: AtomicBool::new(false),
        }
    }

    fn pending(&self) -> MutexGuard<'_, Option<Pending>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn take(&self) -> Option<Pending> {
        self.pending().take()
    }

    /// A hidden start with a tray keeps its request.
    pub(crate) fn take_shown(&self, has_tray: bool) -> Option<Pending> {
        self.pending()
            .take_if(|pending| launch::first_appearance(pending.is_hidden, has_tray) == Appearance::Shown)
    }

    pub fn is_pending(&self) -> bool {
        self.pending().is_some()
    }

    pub fn is_window_due(&self) -> bool {
        self.pending().as_ref().is_some_and(|pending| !pending.is_hidden)
    }

    pub fn is_hidden_pending(&self) -> bool {
        self.pending().as_ref().is_some_and(|pending| pending.is_hidden)
    }

    pub(crate) fn page_loaded(&self) {
        self.is_page_loaded.store(true, Ordering::Relaxed);
    }

    pub fn is_page_loaded(&self) -> bool {
        self.is_page_loaded.load(Ordering::Relaxed)
    }

    pub(crate) fn ask_for_window(&self) -> Asked {
        match self.pending().as_mut() {
            None => Asked::Nothing,
            Some(pending) if pending.is_hidden => {
                pending.is_hidden = false;
                Asked::Turned
            }
            Some(_) => Asked::Due,
        }
    }

    pub(crate) fn clock(&self) -> Arc<dyn ClockPort> {
        Arc::clone(&self.clock)
    }

    pub fn deadline(&self) -> Option<Instant> {
        *self.deadline.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn arm(&self, deadline: Instant) {
        *self.deadline.lock().unwrap_or_else(PoisonError::into_inner) = Some(deadline);
    }

    pub(crate) fn keep_wait(&self, wait: JoinHandle<()>) {
        let replaced = self
            .wait
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(wait);
        if let Some(earlier) = replaced {
            earlier.abort();
        }
    }

    pub async fn settled(&self) {
        let wait = self.wait.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(wait) = wait {
            drop(wait.await);
        }
    }
}
