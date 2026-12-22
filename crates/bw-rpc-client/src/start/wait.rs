//! How long a client waits for an engine it started, and when it starts
//! it again (ARCHITECTURE §2): one rule for the CLI and the desktop. The
//! wait is a number of polls on Tokio's clock; the pause before a start
//! again is counted in polls too, so it never lengthens the wait.

use std::time::Duration;

use super::RESTART_PAUSE;

/// How a started engine is waited for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// Between tries.
    pub poll: Duration,
    /// Tries before the wait gives up: 30 s of polls by default.
    pub attempts: u32,
    /// Before an engine that found the data folder held is started again.
    pub restart: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            poll: Duration::from_millis(100),
            attempts: 300,
            restart: RESTART_PAUSE,
        }
    }
}

impl Pace {
    /// How long the wait lasts: its tries, each a poll after the last.
    pub fn bound(&self) -> Duration {
        self.poll.saturating_mul(self.attempts)
    }

    /// The polls the pause before a start again takes, at least one.
    fn pause_polls(&self) -> u32 {
        if self.poll.is_zero() {
            return 1;
        }
        let polls = self.restart.as_nanos().div_ceil(self.poll.as_nanos()).max(1);
        u32::try_from(polls).unwrap_or(u32::MAX)
    }
}

/// What the next try is to do first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Try,
    /// The pause is over: start the engine again, then try.
    StartAgain,
}

/// A wait under way.
#[derive(Debug)]
pub struct Wait {
    pace: Pace,
    tried: u32,
    /// Tries left before the engine is started again, while paused.
    paused: Option<u32>,
}

impl Wait {
    pub fn new(pace: Pace) -> Self {
        Self {
            pace,
            tried: 0,
            paused: None,
        }
    }

    /// Sleeps one poll, then says what the try is to do; `None` once every
    /// try is spent.
    pub async fn next(&mut self) -> Option<Turn> {
        if self.tried == self.pace.attempts {
            return None;
        }
        self.tried += 1;
        tokio::time::sleep(self.pace.poll).await;
        let turn = match self.paused.as_mut() {
            Some(0) => Turn::StartAgain,
            Some(left) => {
                *left -= 1;
                Turn::Try
            }
            None => Turn::Try,
        };
        if turn == Turn::StartAgain {
            self.paused = None;
        }
        Some(turn)
    }

    /// The engine is to be started again once the pause is over: the try
    /// that many polls after this one starts it.
    pub fn pause(&mut self) {
        self.paused = Some(self.pace.pause_polls() - 1);
    }
}
