//! The session's state as every window was last told it, which a window
//! joining starts from, and the failures in a row that make Start failed.
//! The shell alone says Start failed (#433): at once for a first start or a
//! restart, and at the third failure in a row once a session ended, as the
//! windows reconnect. A failure is a start that fails, or a session that
//! ends by itself within [`RAN_FOR`] of connecting; one that stays
//! connected that long starts the count again (FEATURES §5 "Engine
//! connection", #604). Times are the shell's monotonic clock.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::change::{Change, NotOpen, StartFailed};

/// Failures in a row that are Start failed.
const FAILURES: usize = 3;
/// A session connected this long ran: the count starts again, and its end
/// is no failure.
const RAN_FOR: Duration = Duration::from_secs(60);

#[derive(Default)]
enum Phase {
    /// A session is open, or the first start or a restart is under way: a
    /// start that fails is Start failed.
    #[default]
    Starting,
    /// A session ended; the windows reconnect.
    Stopped,
    Failed(StartFailed),
}

/// The session told connected: its generation, and when it was first told.
#[derive(Clone, Copy)]
struct Opened {
    generation: u64,
    at: Instant,
}

#[derive(Default)]
struct State {
    phase: Phase,
    failures: usize,
    opened: Option<Opened>,
}

impl State {
    /// The open session, once it has been connected for [`RAN_FOR`] by
    /// `now`, has started the count again.
    fn settle(&mut self, now: Instant) {
        let has_run = self
            .opened
            .is_some_and(|opened| now.duration_since(opened.at) >= RAN_FOR);
        if has_run {
            self.failures = 0;
        }
    }

    /// Counts one failure; whether it is the one that makes Start failed.
    fn fail(&mut self) -> bool {
        self.failures += 1;
        self.failures >= FAILURES
    }

    fn connected(&mut self, generation: u64, now: Instant) {
        let is_same = self.opened.is_some_and(|opened| opened.generation == generation);
        if !is_same {
            self.opened = Some(Opened { generation, at: now });
        }
    }
}

/// What a session that ended by itself comes to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Ended {
    /// The windows reconnect.
    Stopped,
    /// The engine keeps stopping: Start failed, which every window is to be
    /// told.
    KeepsStopping,
}

#[derive(Default)]
pub(super) struct Current(Mutex<State>);

impl Current {
    /// Every window is told `change`, at `now`. A planned stop (Quit, a
    /// restart, an update) neither counts nor starts the count again.
    pub(super) fn record(&self, change: &Change, now: Instant) {
        let mut state = self.state();
        state.settle(now);
        match change {
            Change::Connected { info } => {
                state.phase = Phase::Starting;
                state.connected(info.generation, now);
            }
            Change::Restarting => {
                state.phase = Phase::Starting;
                state.opened = None;
            }
            Change::Stopped => {
                state.phase = Phase::Stopped;
                state.opened = None;
            }
            Change::Failed(failed) => {
                state.phase = Phase::Failed(failed.clone());
                state.opened = None;
            }
        }
    }

    /// The person pressed Restart engine, or Start with default settings,
    /// and the start it begins gets the full sequence again (#652). Neither
    /// Start failed nor the shell's own restarts do this.
    pub(super) fn start_again(&self) {
        self.state().failures = 0;
    }

    /// Start failed, while it is what every window was last told.
    pub(super) fn failed(&self) -> Option<StartFailed> {
        match &self.state().phase {
            Phase::Failed(failed) => Some(failed.clone()),
            Phase::Starting | Phase::Stopped => None,
        }
    }

    /// What a start that failed comes to: still stopped, once a session
    /// ended, while fewer than [`FAILURES`] have failed in a row, and
    /// otherwise Start failed, which every window is to be told.
    pub(super) fn start_failed(&self, failed: StartFailed) -> NotOpen {
        let mut state = self.state();
        let is_start_failed = state.fail();
        if matches!(state.phase, Phase::Stopped) && !is_start_failed {
            return NotOpen::Stopped {
                generation: failed.generation,
            };
        }
        NotOpen::Failed(failed)
    }

    /// The open session ended by itself, at `now`: a failure when it ended
    /// within [`RAN_FOR`] of connecting.
    pub(super) fn ended(&self, now: Instant) -> Ended {
        let mut state = self.state();
        state.settle(now);
        let opened = state.opened.take();
        let is_soon = opened.is_some_and(|opened| now.duration_since(opened.at) < RAN_FOR);
        if is_soon && state.fail() {
            return Ended::KeepsStopping;
        }
        Ended::Stopped
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests;
