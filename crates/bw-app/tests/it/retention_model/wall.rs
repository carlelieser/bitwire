#[derive(Clone, Copy, Debug, Default)]
pub struct Wall {
    error: i64,
    /// Seconds gained per hour of true time from `since`; negative loses.
    gain: i64,
    since: i64,
}

impl Wall {
    pub fn error(self, now: i64) -> i64 {
        self.error + self.gain * (now - self.since) / 3_600
    }

    pub fn gain(self) -> i64 {
        self.gain
    }

    pub fn reads(self, now: i64) -> i64 {
        now + self.error(now)
    }

    pub fn correct(now: i64) -> Self {
        Self {
            since: now,
            ..Self::default()
        }
    }

    pub fn stepped(self, now: i64, seconds: i64) -> Self {
        Self {
            error: self.error(now) + seconds,
            since: now,
            ..self
        }
    }

    pub fn gaining(self, now: i64, gain: i64) -> Self {
        Self {
            error: self.error(now),
            gain,
            since: now,
        }
    }

    pub fn restored(self, now: i64, wall: i64) -> Self {
        Self {
            error: wall - now,
            since: now,
            ..self
        }
    }
}
