//! One wait rule for the CLI and the desktop (ARCHITECTURE §2). The pause before
//! a restart is counted in polls too, so it never lengthens the wait.

use std::time::Duration;

use super::RESTART_PAUSE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    pub poll: Duration,
    pub attempts: u32,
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
    pub fn bound(&self) -> Duration {
        self.poll.saturating_mul(self.attempts)
    }

    fn pause_polls(&self) -> u32 {
        if self.poll.is_zero() {
            return 1;
        }
        let polls = self.restart.as_nanos().div_ceil(self.poll.as_nanos()).max(1);
        u32::try_from(polls).unwrap_or(u32::MAX)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Try,
    StartAgain,
}

#[derive(Debug)]
pub struct Wait {
    pace: Pace,
    tried: u32,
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

    /// `None` once every try is spent.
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

    pub fn pause(&mut self) {
        self.paused = Some(self.pace.pause_polls() - 1);
    }
}
