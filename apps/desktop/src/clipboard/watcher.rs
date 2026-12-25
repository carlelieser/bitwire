//! Picks the Linux clipboard watcher for a desktop and restarts it after a failure.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    Wayland,
    X11,
}

/// X11 through XWayland would read the clipboard in the background where the
/// desktop does not allow it, so Wayland wins.
pub fn display_of(has_wayland: bool, has_x11: bool) -> Option<Display> {
    if has_wayland {
        return Some(Display::Wayland);
    }
    has_x11.then_some(Display::X11)
}

/// The wait doubles at each failure in a row, so a desktop whose clipboard
/// keeps failing is not retried every look.
pub const FIRST_RETRY: Duration = Duration::from_secs(1);
pub const LONGEST_RETRY: Duration = Duration::from_secs(60);

pub struct Restarting<W> {
    clock: Arc<dyn ClockPort>,
    state: Mutex<State<W>>,
}

struct State<W> {
    current: Option<Arc<W>>,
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

    /// Until the next start is due, returns why the last one failed.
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

    /// A failing `using` stops the watcher; a working one resets the wait.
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

    /// The next start is at once.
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

    /// Poisoning is ignored: nothing in it is left half changed.
    fn state(&self) -> MutexGuard<'_, State<W>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
