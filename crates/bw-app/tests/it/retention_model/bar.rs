//! The bar's exception, kept from the engine's readings alone: which
//! readings kept step for an hour, and how far off the true time they
//! were. See the definitions at the top of `main.rs`.

/// How far, in seconds, a reading may stray and keep step (F-3.4's 2 minutes).
pub const SLACK: i64 = 120;
/// The running time a reading keeps step for before it can be believed.
pub const HOLD: u64 = 3_600;

/// A reading the engine took in: at a pass, a mark, or a stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub wall: i64,
    /// Seconds since boot, on the clock that counts through sleep.
    pub at: u64,
    pub truth: i64,
    /// Which run of the engine took it.
    pub run: u32,
}

impl Reading {
    pub fn error(self) -> i64 {
        self.wall - self.truth
    }

    /// The wall time this reading expects at `at`, had the clock kept pace.
    fn expected(self, at: u64) -> i64 {
        self.wall + i64::try_from(at - self.at).expect("seconds")
    }
}

/// A reading followed while later ones keep step with it.
#[derive(Clone, Copy, Debug)]
struct Window {
    error: i64,
    /// Whether its error began at a start behind the last: not excused.
    is_excluded: bool,
    anchor: Reading,
    /// Running time kept up to the anchor.
    kept: u64,
    /// A reading of the anchor's run has kept step after it.
    is_credited: bool,
    /// The time the last run expected as this run started, which a
    /// reading off the anchor is checked against until credited.
    recheck: Option<i64>,
}

impl Window {
    fn starting(reading: Reading, is_excluded: bool) -> Self {
        Self {
            error: reading.error(),
            is_excluded,
            anchor: reading,
            kept: 0,
            is_credited: false,
            recheck: None,
        }
    }

    fn total(self, at: u64) -> u64 {
        self.kept + (at - self.anchor.at)
    }

    /// This window after `now`, or `None` once `now` breaks it.
    fn follow(self, last: Reading, now: Reading) -> Option<Self> {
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

    /// Across a restart: goes on from `now` unless it reads behind the
    /// time the last reading expected.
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

/// The readings so far, and the errors of those that kept step for an hour.
#[derive(Debug, Default)]
pub struct Bar {
    last: Option<Reading>,
    is_last_excluded: bool,
    windows: Vec<Window>,
    /// The largest error ahead of a reading that kept step for an hour.
    pub ahead: i64,
    /// The largest error behind of a reading that kept step for an hour.
    pub behind: i64,
    /// A reading wrong by more than the slack kept step for an hour.
    pub is_excepted: bool,
}

impl Bar {
    /// How much earlier than due by the true time a job may go now.
    pub fn allowance(&self) -> i64 {
        SLACK + self.ahead + self.behind
    }

    pub fn take(&mut self, now: Reading) {
        let is_excluded = self.is_excluded(now);
        if let Some(last) = self.last {
            let windows = std::mem::take(&mut self.windows);
            for window in windows.into_iter().filter_map(|window| window.follow(last, now)) {
                self.hold_or_keep(window, now.at);
            }
        }
        self.hold_or_keep(Window::starting(now, is_excluded), now.at);
        self.last = Some(now);
        self.is_last_excluded = is_excluded;
    }

    fn hold_or_keep(&mut self, window: Window, at: u64) {
        if window.total(at) < HOLD {
            self.windows.push(window);
            return;
        }
        if window.is_excluded {
            return;
        }
        self.ahead = self.ahead.max(window.error);
        self.behind = self.behind.max(-window.error);
        self.is_excepted |= window.error.abs() > SLACK;
    }

    /// Whether `now`'s error began at a start that read behind the last
    /// reading of a run whose clock was right: a stale time restored at boot.
    fn is_excluded(&self, now: Reading) -> bool {
        let Some(last) = self.last else {
            return false;
        };
        let is_wrong = now.error().abs() > SLACK;
        let is_unbroken = (now.error() - last.error()).abs() <= SLACK;
        if is_wrong && is_unbroken && self.is_last_excluded {
            return true;
        }
        let is_last_right = last.error().abs() <= SLACK;
        let is_behind = now.run != last.run && now.wall < last.wall - SLACK;
        is_wrong && is_behind && is_last_right
    }
}
