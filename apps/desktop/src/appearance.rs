//! This start's request for the main window until the window first shows:
//! whether the start asked for no window, and the activation token it was
//! given, and the desktop's tray host a hidden start asks (ARCHITECTURE
//! §10.1).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use tauri::async_runtime::JoinHandle;

use crate::activation::Given;
use crate::launch;

/// How long a start waits before it shows its window anyway: for its page
/// to load, or, on a hidden start with no tray host, for one to come.
pub const SHOWING_PATIENCE: Duration = Duration::from_secs(10);

/// What shows tray icons on this desktop, as a hidden start asks it.
#[async_trait]
pub trait TrayHost: Send + Sync {
    /// Whether one shows tray icons now; `false` when it can't be asked.
    async fn is_present(&self) -> bool;
    /// Ends once one has come; never where none can come.
    async fn appeared(&self);
}

/// The desktop's own: on Linux the StatusNotifierWatcher on the session
/// bus; elsewhere the system tray or menu bar, always there.
pub struct SystemTrayHost;

#[async_trait]
impl TrayHost for SystemTrayHost {
    async fn is_present(&self) -> bool {
        #[cfg(target_os = "linux")]
        return crate::tray_host::is_present().await;
        #[cfg(not(target_os = "linux"))]
        true
    }

    async fn appeared(&self) {
        #[cfg(target_os = "linux")]
        crate::tray_host::appeared().await;
        #[cfg(not(target_os = "linux"))]
        std::future::pending::<()>().await;
    }
}

/// Managed as app state; once taken, or settled by an earlier showing, the
/// window's first showing is over.
pub struct FirstAppearance {
    pending: Mutex<Option<Pending>>,
    clock: Arc<dyn ClockPort>,
    wait: Mutex<Option<JoinHandle<()>>>,
    deadline: Mutex<Option<Instant>>,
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
        let is_hidden = launch::is_hidden_start(argv);
        Self {
            pending: Mutex::new(Some(Pending { is_hidden, given })),
            clock,
            wait: Mutex::new(None),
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
