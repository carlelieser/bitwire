//! Liveness on an ordinary machine, whose wall clock reads the true time
//! throughout: the holds F-3.4's schedule gives (each run's first reading
//! watched, a watch going on across restarts until it has an hour of
//! running time, then a hold each hour of a run), the ageing start each
//! hold or completion gives a job, and the time the history ages by. A
//! job is due by that schedule once the time it ages by is its policy past
//! its ageing start; the engine must have removed it by the pass after.

use std::collections::BTreeMap;

use super::bar::{HOLD, Reading, SLACK};

/// A reading followed: its wall time, the time since boot it was read at,
/// and the last place handed out before it.
#[derive(Clone, Copy, Debug)]
struct Line {
    wall: i64,
    at: u64,
    place: u64,
}

impl Line {
    fn expected(self, at: u64) -> i64 {
        self.wall + i64::try_from(at - self.at).expect("seconds")
    }
}

#[derive(Clone, Copy, Debug)]
struct Watch {
    first: i64,
    /// Where this run follows it from; `None` until the run's first reading.
    anchor: Option<u64>,
    watched: u64,
    place: u64,
}

impl Watch {
    fn watched(self, at: u64) -> u64 {
        self.watched + self.anchor.map_or(0, |anchor| at - anchor)
    }
}

/// A job by its place in the completion order.
#[derive(Clone, Copy, Debug)]
struct Job {
    completed_at: i64,
    starts: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Live {
    trusted: Option<Line>,
    highest: Option<i64>,
    watch: Option<Watch>,
    follow: Option<Line>,
    has_held: bool,
    has_read: bool,
    first_place: Option<u64>,
    jobs: BTreeMap<u64, Job>,
}

impl Live {
    /// The belief a run starts from: `seen`, as the last run left it.
    pub fn starting(seen: Option<i64>) -> Self {
        Self {
            trusted: seen.map(|wall| Line {
                wall,
                at: 0,
                place: 0,
            }),
            highest: seen,
            ..Self::default()
        }
    }

    /// A job stored, at `place`, not yet ageing.
    pub fn stored(&mut self, place: u64, completed_at: i64) {
        let job = Job {
            completed_at,
            starts: None,
        };
        self.jobs.insert(place, job);
    }

    /// A job completes at `place` as the wall clock reads `now`, as
    /// `completed_at` stamps it.
    pub fn completed(&mut self, place: u64, now: Reading, completed_at: i64) {
        let starts = self.ageing_start(now).map(|at| at.max(completed_at));
        self.jobs.insert(place, Job { completed_at, starts });
    }

    pub fn removed(&mut self, place: u64) {
        self.jobs.remove(&place);
    }

    /// When the job at `place` starts to age, if it does yet.
    pub fn starts(&self, place: u64) -> Option<i64> {
        self.jobs.get(&place).and_then(|job| job.starts)
    }

    /// The time the history ages by after the last reading, at `at`.
    pub fn ages_by(&self, at: u64) -> Option<i64> {
        self.trusted.map(|trusted| trusted.expected(at))
    }

    /// What a run leaves: a watch goes on, a following does not.
    pub fn restarted(&self, last: Reading) -> Self {
        let watch = self.watch.map(|watch| Watch {
            anchor: None,
            watched: watch.watched(last.at),
            ..watch
        });
        let seen = self.ages_by(last.at);
        Self {
            watch,
            highest: self.highest.max(seen),
            jobs: self.jobs.clone(),
            ..Self::starting(seen)
        }
    }

    fn ageing_start(&self, now: Reading) -> Option<i64> {
        let trusted = self.trusted.filter(|_| self.has_held && self.watch.is_none())?;
        let expected = trusted.expected(now.at);
        let at = now.wall.min(expected);
        let is_in_step = (now.wall - expected).abs() <= SLACK;
        let is_behind = self.highest.is_some_and(|highest| at < highest - SLACK);
        (is_in_step && !is_behind).then(|| self.highest.map_or(at, |highest| highest.max(at)))
    }

    /// Takes in a reading, read after `place` was the last place handed out.
    pub fn take(&mut self, now: Reading, place: u64) {
        self.first_place.get_or_insert(place);
        if let Some(watch) = self.watch.as_mut() {
            watch.anchor.get_or_insert(now.at);
        }
        match self.watch {
            Some(watch) => self.watch_step(watch, now, place),
            None => self.judge(now, place),
        }
        self.highest = self.highest.max(self.ages_by(now.at));
        self.has_read = true;
    }

    fn watch_step(&mut self, watch: Watch, now: Reading, place: u64) {
        let watched = watch.watched(now.at);
        if watched >= HOLD {
            let belief = watch.first + i64::try_from(watched).expect("seconds");
            self.hold(belief, watch.place, now);
            self.judge(now, place);
        }
    }

    fn judge(&mut self, now: Reading, place: u64) {
        let line = Line {
            wall: now.wall,
            at: now.at,
            place,
        };
        let trusted = self.trusted.filter(|_| self.has_read);
        let is_in_step = trusted.is_some_and(|trusted| (now.wall - trusted.expected(now.at)).abs() <= SLACK);
        if !is_in_step {
            self.watch = Some(Watch {
                first: now.wall,
                anchor: Some(now.at),
                watched: 0,
                place,
            });
            self.follow = None;
            return;
        }
        match self.follow {
            Some(from) if now.at >= from.at + HOLD => {
                self.hold(now.wall.min(from.expected(now.at)), from.place, now);
                self.follow = Some(line);
            }
            Some(_) => {}
            None => self.follow = Some(line),
        }
    }

    fn hold(&mut self, belief: i64, through: u64, now: Reading) {
        let is_behind = self.highest.is_some_and(|highest| belief < highest - SLACK);
        let first = self.first_place.unwrap_or(through);
        let through = if is_behind { through.min(first) } else { through };
        let at = self.highest.map_or(belief, |highest| highest.max(belief));
        for (_, job) in self.jobs.range_mut(..=through) {
            job.starts.get_or_insert(at.max(job.completed_at));
        }
        self.has_held |= !is_behind && (now.wall - belief).abs() <= SLACK;
        self.trusted = Some(Line {
            wall: belief,
            at: now.at,
            place: through,
        });
        self.watch = None;
    }
}
