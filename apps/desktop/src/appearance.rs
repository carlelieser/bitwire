//! This start's request for the main window until the window first shows:
//! whether the start asked for no window, and the activation token it was
//! given (ARCHITECTURE §10.1).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bw_core::ports::ClockPort;
use tauri::async_runtime::JoinHandle;

use crate::activation::Given;
use crate::launch;

/// How long a start that shows its window waits for the page to load
/// before it shows the window anyway.
pub const PAGE_PATIENCE: Duration = Duration::from_secs(10);

/// Managed as app state; once taken, or settled by an earlier showing, the
/// window's first showing is over.
pub struct FirstAppearance {
    pending: Mutex<Option<Pending>>,
    clock: Arc<dyn ClockPort>,
    deadline: Mutex<Option<JoinHandle<()>>>,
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
    /// was given; `clock` times the wait for the page.
    pub fn for_start(argv: &[String], given: Given, clock: Arc<dyn ClockPort>) -> Self {
        let is_hidden = launch::is_hidden_start(argv);
        Self {
            pending: Mutex::new(Some(Pending { is_hidden, given })),
            clock,
            deadline: Mutex::new(None),
        }
    }

    fn pending(&self) -> MutexGuard<'_, Option<Pending>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn take(&self) -> Option<Pending> {
        self.pending().take()
    }

    /// Whether this start's first showing is still to come and will show
    /// the window.
    pub fn is_window_due(&self) -> bool {
        self.pending().as_ref().is_some_and(|pending| !pending.is_hidden)
    }

    /// Whether this start asked for no window and has not shown it yet.
    pub fn is_hidden_pending(&self) -> bool {
        self.pending().as_ref().is_some_and(|pending| pending.is_hidden)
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

    pub(crate) fn keep_deadline(&self, deadline: JoinHandle<()>) {
        let replaced = self
            .deadline
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(deadline);
        if let Some(earlier) = replaced {
            earlier.abort();
        }
    }

    /// Waits for the wait on the page, if one was started, to end.
    pub async fn settled(&self) {
        let deadline = self
            .deadline
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(deadline) = deadline {
            drop(deadline.await);
        }
    }
}
