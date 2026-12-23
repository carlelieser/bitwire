//! The bar's exception, kept from the engine's readings alone: the
//! windows of readings that kept step for an hour, the true times each
//! was in force over, and how far off the true time it read. See the
//! definitions at the top of `mod.rs`.

/// How far, in seconds, a reading may stray and keep step (F-3.4's 2 minutes).
pub const SLACK: i64 = 120;
/// The running time a reading keeps step for before it can be believed.
pub const HOLD: u64 = 3_600;

/// A reading the engine took in: at a pass, a mark, a stop, a
/// completion, an Undo, or a count.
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

/// A qualifying window: a wall clock that kept step for an hour, by the
/// true times it was in force over.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub error: i64,
    /// The true time of its first reading.
    from: i64,
    /// The true time of the last reading that kept step with it.
    through: i64,
    /// The true time of the first reading that broke it; `None` while it
    /// goes on.
    until: Option<i64>,
}

impl Held {
    /// Whether it was in force at some time from `start` to `end`: from
    /// its first reading through its last, and on until one broke it.
    fn is_in_force(self, start: i64, end: i64) -> bool {
        let is_ended = self.through < start && self.until.is_some_and(|until| until <= start);
        self.from <= end && !is_ended
    }
}

/// A job's ageing start as first seen written: the true time it was seen
/// at, and the time it ages from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub seen_at: i64,
    pub ages_from: i64,
}

/// How much earlier than due by the true time one job may go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowance {
    /// The largest error ahead of a window in force while it aged.
    pub ahead: i64,
    /// The largest error behind of a window in force as its ageing start
    /// was written.
    pub behind: i64,
}

impl Allowance {
    pub fn total(self) -> i64 {
        SLACK + self.ahead + self.behind
    }
}

/// A reading followed while later ones keep step with it.
#[derive(Clone, Copy, Debug)]
struct Window {
    error: i64,
    /// It began at a start behind the last reading: never excused.
    is_excluded: bool,
    from: i64,
    /// The true time of the last reading that kept step with it.
    through: i64,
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
            from: reading.truth,
            through: reading.truth,
            anchor: reading,
            kept: 0,
            is_credited: false,
            recheck: None,
        }
    }

    fn total(self, at: u64) -> u64 {
        self.kept + (at - self.anchor.at)
    }

    /// As a window begun at `fresh` goes on from here: the same line, in
    /// the same run, the same error, and no recheck under way.
    fn covers(self, fresh: Self) -> bool {
        let is_same_line = self.anchor.run == fresh.anchor.run && self.anchor.error() == fresh.anchor.error();
        let is_settled = self.is_credited || self.recheck.is_none();
        is_same_line && is_settled && (self.error, self.is_excluded) == (fresh.error, fresh.is_excluded)
    }

    /// The span it was in force over, once it kept step for an hour and
    /// its error is not excluded; `until` the true time it was broken at.
    fn held(self, at: u64, until: Option<i64>) -> Option<Held> {
        let is_held = self.total(at) >= HOLD && !self.is_excluded;
        is_held.then_some(Held {
            error: self.error,
            from: self.from,
            through: self.through,
            until,
        })
    }

    /// This window after `now`, or `None` once `now` breaks it.
    fn follow(self, last: Reading, now: Reading) -> Option<Self> {
        let through = now.truth;
        self.carried(last, now).map(|window| Self { through, ..window })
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

/// The readings so far: the windows still followed, and the spans of
/// those that kept step for an hour and were broken since.
#[derive(Debug, Default)]
pub struct Bar {
    last: Option<Reading>,
    is_last_excluded: bool,
    windows: Vec<Window>,
    broken: Vec<Held>,
}

impl Bar {
    pub fn take(&mut self, now: Reading) {
        let is_excluded = self.is_excluded(now);
        let mut windows = Vec::new();
        if let Some(last) = self.last {
            for window in std::mem::take(&mut self.windows) {
                match window.follow(last, now) {
                    Some(window) => windows.push(window),
                    None => self.broken.extend(window.held(last.at, Some(now.truth))),
                }
            }
        }
        let fresh = Window::starting(now, is_excluded);
        if !windows.iter().any(|window| window.covers(fresh)) {
            windows.push(fresh);
        }
        self.windows = windows;
        self.last = Some(now);
        self.is_last_excluded = is_excluded;
    }

    /// The windows that kept step for an hour so far, broken or not.
    pub fn held(&self) -> Vec<Held> {
        let open = self.last.map(|last| {
            self.windows
                .iter()
                .filter_map(move |window| window.held(last.at, None))
        });
        self.broken
            .iter()
            .copied()
            .chain(open.into_iter().flatten())
            .collect()
    }

    /// For a job that completed or came back by Undo at `origin`, whose
    /// ageing start was seen written as `stamp`, removed at `now`: a window
    /// ahead counts when in force while it aged; one behind when in force
    /// before its ageing start was seen written, by no more than that
    /// start is before `origin`.
    pub fn allowance(&self, origin: i64, stamp: Option<Stamp>, now: i64) -> Allowance {
        let held = self.held();
        let largest = |is_ahead: bool, end: i64| {
            held.iter()
                .filter(|held| (held.error > 0) == is_ahead && held.is_in_force(origin, end))
                .map(|held| held.error.abs())
                .max()
                .unwrap_or(0)
        };
        let end = stamp.map_or(now, |stamp| stamp.seen_at);
        let before = stamp.map_or(i64::MAX, |stamp| (origin - stamp.ages_from).max(0));
        Allowance {
            ahead: largest(true, now),
            behind: largest(false, end).min(before),
        }
    }

    /// Whether a window wrong by more than the slack kept step for an hour.
    pub fn is_excepted(&self) -> bool {
        self.held().iter().any(|held| held.error.abs() > SLACK)
    }

    /// Whether `now` is a run's first reading more than the slack behind
    /// the last reading of the run before, whatever that run read, or
    /// carries the error of such a start on in its run.
    fn is_excluded(&self, now: Reading) -> bool {
        let Some(last) = self.last else {
            return false;
        };
        let is_same_run = now.run == last.run;
        let is_behind_start = !is_same_run && now.wall < last.wall - SLACK;
        let is_unbroken = (now.error() - last.error()).abs() <= SLACK;
        is_behind_start || (is_same_run && self.is_last_excluded && is_unbroken)
    }
}
