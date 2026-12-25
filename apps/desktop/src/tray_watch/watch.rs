//! The rule, with no window, bus or task in it: from whether the window is
//! hidden in the tray, whether a host is there and the time, whether a wait
//! is on and when the window comes back.

use std::time::Instant;

use crate::appearance::SHOWING_PATIENCE;

#[derive(Debug, Default)]
pub struct Watch {
    is_hidden: bool,
    /// `None` until the host is first told.
    is_host: Option<bool>,
    deadline: Option<Instant>,
}

impl Watch {
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub fn hidden(&mut self, now: Instant) {
        self.is_hidden = true;
        self.arm(now);
    }

    pub fn shown(&mut self) {
        self.is_hidden = false;
        self.deadline = None;
    }

    /// The wait is counted from the first time no host was there, never put off.
    pub fn told(&mut self, is_host: bool, now: Instant) {
        self.is_host = Some(is_host);
        if is_host {
            self.deadline = None;
        } else {
            self.arm(now);
        }
    }

    /// Acts though named as a question: `true` once the window is to come back.
    pub fn is_over(&mut self, now: Instant) -> bool {
        let is_over = self.deadline.is_some_and(|deadline| now >= deadline);
        if is_over {
            self.deadline = None;
        }
        is_over
    }

    fn arm(&mut self, now: Instant) {
        let is_unwatched = self.is_hidden && self.is_host != Some(true);
        if is_unwatched && self.deadline.is_none() {
            self.deadline = Some(now + SHOWING_PATIENCE);
        }
    }
}
