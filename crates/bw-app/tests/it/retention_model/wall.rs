//! How far the machine's wall clock reads off the true time, as the steps
//! set it: an error at some true time, gaining or losing at a rate since.

/// The error of the wall clock, in seconds ahead of the true time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wall {
    /// The error at `since`.
    error: i64,
    /// Seconds gained per hour of true time from `since`; negative loses.
    gain: i64,
    since: i64,
}

impl Wall {
    /// The error at true time `now`.
    pub fn error(self, now: i64) -> i64 {
        self.error + self.gain * (now - self.since) / 3_600
    }

    /// Seconds gained per hour; negative loses.
    pub fn gain(self) -> i64 {
        self.gain
    }

    /// The wall time at true time `now`.
    pub fn reads(self, now: i64) -> i64 {
        now + self.error(now)
    }

    /// Set to the true time, and keeping it.
    pub fn correct(now: i64) -> Self {
        Self {
            since: now,
            ..Self::default()
        }
    }

    /// Stepped by `seconds` at `now`, gaining as before.
    pub fn stepped(self, now: i64, seconds: i64) -> Self {
        Self {
            error: self.error(now) + seconds,
            since: now,
            ..self
        }
    }

    /// Gaining `gain` seconds an hour from `now`.
    pub fn gaining(self, now: i64, gain: i64) -> Self {
        Self {
            error: self.error(now),
            gain,
            since: now,
        }
    }

    /// Reading `wall` at `now`, gaining as before: a stale time restored
    /// at boot.
    pub fn restored(self, now: i64, wall: i64) -> Self {
        Self {
            error: wall - now,
            since: now,
            ..self
        }
    }
}
