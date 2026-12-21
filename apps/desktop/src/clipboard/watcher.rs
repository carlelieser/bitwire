//! A clipboard that has to be watched for changes (Linux): which watcher a
//! desktop gets, and keeping it running, started again after it failed.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;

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

/// The wait before a watcher that failed is started again, doubled at each
/// failure in a row up to the longest: a desktop whose clipboard keeps
/// failing is not tried every look.
pub const FIRST_RETRY: Duration = Duration::from_secs(1);
pub const LONGEST_RETRY: Duration = Duration::from_secs(60);

/// A watcher started on first use; a start or a use that fails leaves none,
/// and the next start waits [`FIRST_RETRY`], then twice as long after each
/// failure in a row, until a use works.
pub struct Restarting<W> {
    clock: Arc<dyn ClockPort>,
    state: Mutex<State<W>>,
}

struct State<W> {
    current: Option<Arc<W>>,
    /// The last failure, the wait that followed it, and when the next start may be.
    failed: Option<Failed>,
}

struct Failed {
    cause: String,
    wait: Duration,
    retry_at: Instant,
}

impl<W> Restarting<W> {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        Self {
            clock,
            state: Mutex::new(State {
                current: None,
                failed: None,
            }),
        }
    }

    /// The running watcher, or one `start` makes now; until the next start
    /// is due, why the last one failed.
    pub fn get(&self, start: impl FnOnce() -> Result<W, String>) -> Result<Arc<W>, String> {
        let mut state = self.state();
        if let Some(watcher) = &state.current {
            return Ok(Arc::clone(watcher));
        }
        if let Some(failed) = state
            .failed
            .as_ref()
            .filter(|failed| self.clock.now() < failed.retry_at)
        {
            return Err(failed.cause.clone());
        }
        let started = Arc::new(start().inspect_err(|cause| self.failed(&mut state, cause))?);
        state.current = Some(Arc::clone(&started));
        Ok(started)
    }

    /// What `using` finds in the running watcher; when it fails, the watcher
    /// is stopped, and when it works, the next failure waits the first wait again.
    pub fn with<T>(
        &self,
        start: impl FnOnce() -> Result<W, String>,
        using: impl FnOnce(&W) -> Result<T, String>,
    ) -> Result<T, String> {
        let watcher = self.get(start)?;
        let used = using(&watcher);
        let mut state = self.state();
        match &used {
            Ok(_) => state.failed = None,
            Err(cause) => {
                state.current = None;
                self.failed(&mut state, cause);
            }
        }
        used
    }

    /// Stops the watcher, as when the monitor is switched off; the next start is at once.
    pub fn stop(&self) {
        let mut state = self.state();
        state.current = None;
        state.failed = None;
    }

    fn failed(&self, state: &mut State<W>, cause: &str) {
        let wait = state
            .failed
            .as_ref()
            .map_or(FIRST_RETRY, |failed| (failed.wait * 2).min(LONGEST_RETRY));
        state.failed = Some(Failed {
            cause: cause.to_owned(),
            wait,
            retry_at: self.clock.now() + wait,
        });
    }

    /// Nothing in it is left half changed.
    fn state(&self) -> MutexGuard<'_, State<W>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
