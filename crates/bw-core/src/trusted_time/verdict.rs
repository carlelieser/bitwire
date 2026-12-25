use std::time::Duration;

use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Trusted(Timestamp),
    Pending(Watch),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    pub lower: Option<Timestamp>,
    pub reading: Timestamp,
    pub remaining: Duration,
}

impl Verdict {
    pub fn age_by(self) -> Option<Timestamp> {
        match self {
            Self::Trusted(at) => Some(at),
            Self::Pending(watch) => watch.lower,
        }
    }
}
