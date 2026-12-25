use std::time::Duration;

use super::SLACK;
use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub wall: Timestamp,
    pub at: Duration,
}

impl Reading {
    pub(super) fn expected(self, later: Duration) -> Timestamp {
        let passed = later.saturating_sub(self.at).as_secs();
        Timestamp(
            self.wall
                .0
                .saturating_add(i64::try_from(passed).unwrap_or(i64::MAX)),
        )
    }

    /// Negative is behind.
    pub(super) fn drift(self, later: Self) -> i64 {
        later.wall.0.saturating_sub(self.expected(later.at).0)
    }

    pub(super) fn keeps_pace(self, later: Self) -> bool {
        self.drift(later).unsigned_abs() <= SLACK.as_secs()
    }
}

pub(super) fn slack_seconds() -> i64 {
    i64::try_from(SLACK.as_secs()).unwrap_or(i64::MAX)
}
