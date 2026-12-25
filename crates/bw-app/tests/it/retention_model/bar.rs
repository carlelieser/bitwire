/// How far, in seconds, a reading may stray and keep step.
pub const SLACK: i64 = 120;
/// The running time a reading keeps step for before it can be believed.
pub const HOLD: u64 = 3_600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub wall: i64,
    /// Seconds since boot, on the clock that counts through sleep.
    pub at: u64,
    pub truth: i64,
    pub run: u32,
}

impl Reading {
    pub fn error(self) -> i64 {
        self.wall - self.truth
    }

    fn expected(self, at: u64) -> i64 {
        self.wall + i64::try_from(at - self.at).expect("seconds")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub error: i64,
    pub from: i64,
    pub through: i64,
    pub qualified: i64,
}

#[derive(Clone, Copy, Debug)]
struct Window {
    error: i64,
    /// It began at a start behind the last reading: never excused.
    is_excluded: bool,
    from: i64,
    through: i64,
    anchor: Reading,
    kept: u64,
    is_credited: bool,
    /// The time the last run expected as this run started, which a
    /// reading off the anchor is checked against until credited.
    recheck: Option<i64>,
    qualified: Option<i64>,
    is_newly_qualified: bool,
}

impl Window {
    fn starting(reading: Reading, is_excluded: bool) -> Self {
        Self {
            error: reading.error(),
            is_excluded,
            from: reading.truth,
            through: reading.truth,
            anchor: reading,
            kept: 0,
            is_credited: false,
            recheck: None,
            qualified: None,
            is_newly_qualified: false,
        }
    }

    fn total(self, at: u64) -> u64 {
        self.kept + (at - self.anchor.at)
    }

    fn covers(self, fresh: Self) -> bool {
        let is_same_line = self.anchor.run == fresh.anchor.run && self.anchor.error() == fresh.anchor.error();
        let is_settled = self.is_credited || self.recheck.is_none();
        is_same_line && is_settled && (self.error, self.is_excluded) == (fresh.error, fresh.is_excluded)
    }

    fn held(self) -> Option<Held> {
        let qualified = self.qualified.filter(|_| !self.is_excluded)?;
        Some(Held {
            error: self.error,
            from: self.from,
            through: self.through,
            qualified,
        })
    }

    fn follow(self, last: Reading, now: Reading) -> Option<Self> {
        let window = self.carried(last, now)?;
        let is_qualified = window.total(now.at) >= HOLD;
        let qualified = window.qualified.or(is_qualified.then_some(now.truth));
        Some(Self {
            through: now.truth,
            qualified,
            is_newly_qualified: window.qualified.is_none() && qualified.is_some(),
            ..window
        })
    }

    fn is_short_ahead(self) -> bool {
        self.error > SLACK && !self.is_excluded && self.qualified.is_none()
    }

    fn is_newly_held_behind(self) -> bool {
        self.error < -SLACK && !self.is_excluded && self.is_newly_qualified
    }

    fn carried(self, last: Reading, now: Reading) -> Option<Self> {
        if now.run != last.run {
            return self.restart(last, now);
        }
        if (now.wall - self.anchor.expected(now.at)).abs() <= SLACK {
            let is_credited = self.is_credited || now.at > self.anchor.at;
            return Some(Self { is_credited, ..self });
        }
        let is_rechecked =
            !self.is_credited && self.recheck.is_some_and(|expected| now.wall >= expected - SLACK);
        is_rechecked.then_some(Self { anchor: now, ..self })
    }

    fn restart(self, last: Reading, now: Reading) -> Option<Self> {
        let expected = self.anchor.expected(last.at);
        (now.wall >= expected - SLACK).then_some(Self {
            anchor: now,
            kept: self.total(last.at),
            is_credited: false,
            recheck: Some(expected),
            ..self
        })
    }
}

#[derive(Debug, Default)]
pub struct Bar {
    last: Option<Reading>,
    is_last_excluded: bool,
    windows: Vec<Window>,
    broken: Vec<Held>,
    is_resumed_short: bool,
}

impl Bar {
    pub fn take(&mut self, now: Reading) {
        let is_excluded = self.is_excluded(now);
        let mut windows = Vec::new();
        if let Some(last) = self.last {
            for window in std::mem::take(&mut self.windows) {
                match window.follow(last, now) {
                    Some(window) => windows.push(window),
                    None => self.broken.extend(window.held()),
                }
            }
        }
        let is_new_run = self.last.is_some_and(|last| last.run != now.run);
        self.is_resumed_short = is_new_run && windows.iter().any(|window| window.is_short_ahead());
        let fresh = Window::starting(now, is_excluded);
        if !windows.iter().any(|window| window.covers(fresh)) {
            windows.push(fresh);
        }
        self.windows = windows;
        self.last = Some(now);
        self.is_last_excluded = is_excluded;
    }

    pub fn held(&self) -> Vec<Held> {
        let open = self.windows.iter().filter_map(|window| window.held());
        self.broken.iter().copied().chain(open).collect()
    }

    pub fn is_resumed_short(&self) -> bool {
        self.is_resumed_short
    }

    pub fn is_held_behind(&self) -> bool {
        self.windows.iter().any(|window| window.is_newly_held_behind())
    }

    pub fn last(&self) -> Option<Reading> {
        self.last
    }

    pub fn is_last_excluded(&self) -> bool {
        self.is_last_excluded
    }

    pub fn is_excepted(&self) -> bool {
        self.held().iter().any(|held| held.error.abs() > SLACK)
    }

    fn is_excluded(&self, now: Reading) -> bool {
        let Some(last) = self.last else {
            return false;
        };
        let is_same_run = now.run == last.run;
        let is_behind_start = !is_same_run && now.wall < last.wall - SLACK;
        let is_carried = self.is_last_excluded && (now.error() - last.error()).abs() <= SLACK;
        is_behind_start || (is_same_run && is_carried)
    }
}
