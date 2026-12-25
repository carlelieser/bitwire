//! The session's state as every window was last told it, which a window
//! joining starts from, and the starts that failed since a session ended.
//! The shell alone says Start failed (#433): at once for a first start or a
//! restart, and at the third start in a row to fail once a session ended,
//! as the windows reconnect (FEATURES §5 "Engine connection").

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::change::{Change, NotOpen, StartFailed};

/// Failed starts in a row, once a session ended, that are Start failed.
const FAILED_STARTS: usize = 3;

#[derive(Default)]
enum State {
    /// No session ended since the last start: one that fails is Start failed.
    #[default]
    Starting,
    /// A session ended, and `failed_starts` starts have failed since.
    Stopped {
        failed_starts: usize,
    },
    Failed(StartFailed),
}

#[derive(Default)]
pub(super) struct Current(Mutex<State>);

impl Current {
    /// Every window is told `change`.
    pub(super) fn record(&self, change: &Change) {
        *self.state() = match change {
            Change::Stopped => State::Stopped { failed_starts: 0 },
            Change::Failed(failed) => State::Failed(failed.clone()),
            Change::Connected { .. } | Change::Restarting => State::Starting,
        };
    }

    /// Start failed, while it is what every window was last told.
    pub(super) fn failed(&self) -> Option<StartFailed> {
        match &*self.state() {
            State::Failed(failed) => Some(failed.clone()),
            State::Starting | State::Stopped { .. } => None,
        }
    }

    /// What a start that failed comes to: still stopped while fewer than
    /// [`FAILED_STARTS`] have failed in a row since a session ended, and
    /// otherwise Start failed, which every window is to be told.
    pub(super) fn start_failed(&self, failed: StartFailed) -> NotOpen {
        if let State::Stopped { failed_starts } = &mut *self.state() {
            *failed_starts += 1;
            if *failed_starts < FAILED_STARTS {
                return NotOpen::Stopped {
                    generation: failed.generation,
                };
            }
        }
        NotOpen::Failed(failed)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::{Current, FAILED_STARTS};
    use crate::link::{Failure, Reason};
    use crate::session::change::{Change, NotOpen, StartFailed};

    fn refused(cause: &str) -> StartFailed {
        StartFailed {
            failure: Failure {
                cause: cause.to_owned(),
                reason: Reason::Other,
            },
            generation: 1,
        }
    }

    #[test]
    fn a_first_start_that_fails_is_start_failed_at_once() {
        let current = Current::default();

        let told = current.start_failed(refused("locked"));

        assert_eq!(told, NotOpen::Failed(refused("locked")));
    }

    #[test]
    fn once_a_session_ended_the_third_start_in_a_row_to_fail_is_start_failed() {
        let current = Current::default();
        current.record(&Change::Stopped);

        let told: Vec<NotOpen> = (1..=FAILED_STARTS)
            .map(|start| current.start_failed(refused(&format!("try {start}"))))
            .collect();

        let still_stopped = NotOpen::Stopped { generation: 1 };
        let expected = [
            still_stopped.clone(),
            still_stopped,
            NotOpen::Failed(refused("try 3")),
        ];
        assert_eq!(told, expected);
    }

    #[test]
    fn a_restart_that_fails_after_a_session_ended_is_start_failed_at_once() {
        let current = Current::default();
        current.record(&Change::Stopped);
        current.record(&Change::Restarting);

        let told = current.start_failed(refused("locked"));

        assert_eq!(told, NotOpen::Failed(refused("locked")));
    }

    #[test]
    fn a_window_joining_is_told_start_failed_until_the_engine_connects() {
        let current = Current::default();
        current.record(&Change::Failed(refused("locked")));
        let during = current.failed();
        current.record(&Change::Restarting);

        assert_eq!((during, current.failed()), (Some(refused("locked")), None));
    }
}
