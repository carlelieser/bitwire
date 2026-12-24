//! What a pass may age the history by, as the belief says after a reading.

use std::time::Duration;

use crate::time::Timestamp;

/// What a pass may age the history by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The time to age by: the trusted time, or a wall clock behind it.
    Trusted(Timestamp),
    /// A wall clock reading ahead of the trusted time, watched before it
    /// is believed.
    Pending(Watch),
}

/// A wall clock reading being watched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    /// The time last believed and the running time since; `None` before
    /// any time was believed.
    pub lower: Option<Timestamp>,
    /// What the watched wall clock reads now.
    pub reading: Timestamp,
    /// The running time still to watch it for before it is believed.
    pub remaining: Duration,
}

impl Verdict {
    /// The time the history may age by now: never later than the real
    /// time, while a reading ahead is watched.
    pub fn age_by(self) -> Option<Timestamp> {
        match self {
            Self::Trusted(at) => Some(at),
            Self::Pending(watch) => watch.lower,
        }
    }
}
