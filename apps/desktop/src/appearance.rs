//! This start's request for the main window until the window first shows:
//! whether the start asked for no window, the activation token it was
//! given, and whether the main page has loaded (ARCHITECTURE §10.1).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;
use tauri::async_runtime::JoinHandle;

use crate::activation::Given;
use crate::launch::{self, Appearance};

/// How long the shell waits before it shows the main window anyway: for its
/// page to load, or, while the window is hidden in the tray, for a tray
/// host to be there.
pub const SHOWING_PATIENCE: Duration = Duration::from_secs(10);

/// Managed as app state; once taken, the window's first showing is over. A
/// hidden start keeps its request until the window shows.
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

/// What a request for the window does before its first showing.
pub(crate) enum Asked {
    /// The first showing is over.
    Nothing,
    /// The first showing will show the window.
    Due,
    /// A hidden start now shows the window when it first can.
    Turned,
}

impl FirstAppearance {
    /// For a start with these arguments, the program first, and the token it
    /// was given; `clock` times the waits before the window shows anyway.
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

    /// The request, when its first showing shows the window, on a desktop
    /// with a tray or without; a hidden start with a tray keeps it.
    pub(crate) fn take_shown(&self, has_tray: bool) -> Option<Pending> {
        self.pending()
            .take_if(|pending| launch::first_appearance(pending.is_hidden, has_tray) == Appearance::Shown)
    }

    /// Whether the window has not shown since this start.
    pub fn is_pending(&self) -> bool {
        self.pending().is_some()
    }

    /// Whether this start's first showing is still to come and will show
    /// the window.
    pub fn is_window_due(&self) -> bool {
        self.pending().as_ref().is_some_and(|pending| !pending.is_hidden)
    }

    /// Whether this start asked for no window, and the window has not shown
    /// since.
    pub fn is_hidden_pending(&self) -> bool {
        self.pending().as_ref().is_some_and(|pending| pending.is_hidden)
    }

    /// The main page has loaded.
    pub(crate) fn page_loaded(&self) {
        self.is_page_loaded.store(true, Ordering::Relaxed);
    }

    /// Whether the main page has loaded at least once.
    pub fn is_page_loaded(&self) -> bool {
        self.is_page_loaded.load(Ordering::Relaxed)
    }

    /// A request for the window before it first shows: a hidden start then
    /// shows it too.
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

    /// When the window shows anyway, on the start's clock, once a wait for
    /// it is armed.
    pub fn deadline(&self) -> Option<Instant> {
        *self.deadline.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn arm(&self, deadline: Instant) {
        *self.deadline.lock().unwrap_or_else(PoisonError::into_inner) = Some(deadline);
    }

    /// Keeps `wait`, ending any earlier one.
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

    /// Waits for the wait before the window shows anyway, if one was
    /// started, to end.
    pub async fn settled(&self) {
        let wait = self.wait.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(wait) = wait {
            drop(wait.await);
        }
    }
}
