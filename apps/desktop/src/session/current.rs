//! The session state every window was last told, and the failures in a row
//! that make Start failed (#433, #604).

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::change::{Change, NotOpen, StartFailed};

const FAILURES: usize = 3;
/// A session connected this long ran: the count starts again, and its end
/// is no failure.
const RAN_FOR: Duration = Duration::from_secs(60);

#[derive(Default)]
enum Phase {
    /// A start that fails in this phase is Start failed at once.
    #[default]
    Starting,
    Stopped,
    Failed(StartFailed),
}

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
    fn settle(&mut self, now: Instant) {
        let has_run = self
            .opened
            .is_some_and(|opened| now.duration_since(opened.at) >= RAN_FOR);
        if has_run {
            self.failures = 0;
        }
    }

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

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Ended {
    Stopped,
    KeepsStopping,
}

#[derive(Default)]
pub(super) struct Current(Mutex<State>);

impl Current {
    /// A planned stop (Quit, a restart, an update) neither counts nor resets the count.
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

    /// A person's press gets the full retry sequence again; the shell's own restarts don't (#652).
    pub(super) fn start_again(&self) {
        self.state().failures = 0;
    }

    pub(super) fn failed(&self) -> Option<StartFailed> {
        match &self.state().phase {
            Phase::Failed(failed) => Some(failed.clone()),
            Phase::Starting | Phase::Stopped => None,
        }
    }

    /// After a session ended, windows keep reconnecting until [`FAILURES`] in a row.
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
