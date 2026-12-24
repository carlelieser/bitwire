//! The engine and the machine it runs on, driven step by step through the
//! retention tests' harness: a manual clock that counts through sleep,
//! the wall clock set apart from it, restarts on the stored state.

use std::time::Duration;

use bw_app::Data;
use bw_core::ids::JobId;
use bw_core::ports::ClockPort;
use bw_core::retention::Retention;

use super::Removal;
use super::allowance::Stamp;
use super::bar::{Bar, Reading};
use super::checks::Moment;
use super::coverage::Tally;
use super::highest::Highest;
use super::live::Live;
use super::settled::Settled;
use super::steps::{Boot, Ending, Sequence, Set, Step};
use super::wall::Wall;
use crate::support::history::{Begin, History, START};

/// A flat battery's date: 2001.
const FIRMWARE: i64 = 978_307_200;
const MINUTE: Duration = Duration::from_secs(60);
/// The shortest timer stepped to: the engine's checkpoint ticks every
/// millisecond, and fires late, as each step moves on.
const TIMER: Duration = Duration::from_secs(1);

/// A job the history lists, by what the oracle knows of it.
#[derive(Clone, Copy, Debug)]
pub struct Tracked {
    pub id: JobId,
    pub place: u64,
    /// The true time it completed, or came back by Undo.
    pub origin: i64,
    /// Its ageing start, as first seen written.
    pub stamped: Option<Stamp>,
}

pub struct Machine {
    history: Option<History>,
    pub wall: Wall,
    pub bar: Bar,
    pub highest: Highest,
    /// The schedule an ordinary machine's holds follow, while the wall
    /// clock reads the true time throughout.
    pub live: Option<Live>,
    pub policy: Retention,
    pub run: u32,
    /// The last place in the completion order handed out.
    pub place: u64,
    pub jobs: Vec<Tracked>,
    pub readings: u64,
    pub last: Option<Reading>,
    /// Jobs due by the ordinary schedule, with the run and monotonic time
    /// they were found due at.
    pub due: Vec<(u64, u32, Duration)>,
    pub tally: Tally,
    pub settled: Settled,
    pub removals: Vec<Removal>,
}

impl Machine {
    pub async fn begin(sequence: &Sequence) -> Result<Self, String> {
        let seen = sequence.seen_lag.map(|lag| START - lag);
        let stored: Vec<i64> = sequence.stored.iter().map(|lag| START - lag).collect();
        let history = History::launch(Begin {
            seen: seen.map(|seen| seen.to_string()),
            unaged: stored.clone(),
            mark: MINUTE,
            skew: sequence.start_error,
            ..Begin::new(sequence.policy)
        })
        .await;
        let mut live = sequence.is_clock_correct().then(|| Live::starting(seen));
        let jobs = stored_jobs(stored, history.unaged.clone(), &mut live);
        let mut machine = Self {
            history: Some(history),
            wall: Wall::correct(START).stepped(START, sequence.start_error),
            bar: Bar::default(),
            highest: Highest::starting(seen),
            live,
            policy: sequence.policy,
            run: 0,
            place: u64::try_from(jobs.len()).expect("a count"),
            jobs,
            readings: 0,
            last: None,
            due: Vec::new(),
            tally: Tally::default(),
            settled: Settled::default(),
            removals: Vec::new(),
        };
        machine.settle(Moment::Pass).await?;
        Ok(machine)
    }

    pub fn history(&self) -> &History {
        self.history.as_ref().expect("running")
    }

    /// The true time now.
    pub fn truth(&self) -> i64 {
        self.history().now()
    }

    pub async fn step(&mut self, step: Step) -> Result<(), String> {
        match step {
            Step::Run(length) => self.run_for(length).await,
            Step::Sleep(length) => {
                let seconds = i64::try_from(length.as_secs()).expect("seconds");
                self.settled.slept(self.truth(), seconds);
                self.history().clock.suspend(length);
                self.show_wall();
                Ok(())
            }
            Step::Download => self.download().await,
            Step::RemoveAndUndo(nth) => self.remove_and_undo(nth).await,
            Step::Restart { ending, off, boot } => self.restart(ending, off, boot).await,
            Step::Clock(set) => {
                self.set_clock(set);
                Ok(())
            }
            Step::Policy(policy) => self.set_policy(policy).await,
        }
    }

    /// Puts the wall clock where the model has it at the true time now.
    pub fn show_wall(&self) {
        self.history().set_skew(self.wall.error(self.truth()));
    }

    fn set_clock(&mut self, set: Set) {
        let now = self.truth();
        let was = self.wall.error(now);
        self.wall = match set {
            Set::Correct => Wall::correct(now),
            Set::Step(seconds) => self.wall.stepped(now, seconds),
            Set::Gain(gain) => self.wall.gaining(now, gain),
        };
        self.tally.set(now, was, self.wall.error(now));
        self.show_wall();
    }

    /// Fires the engine's timers one moment at a time until `length` has
    /// passed, the wall clock set at each.
    async fn run_for(&mut self, length: Duration) -> Result<(), String> {
        let clock = self.history().clock.clone();
        let end = clock.elapsed() + length;
        loop {
            let next = clock
                .sleepers()
                .iter()
                .filter(|sleeper| sleeper.due - sleeper.started >= TIMER)
                .map(|sleeper| sleeper.due)
                .filter(|due| *due <= end)
                .min();
            let at = next.unwrap_or(end);
            let truth = self.truth() + i64::try_from((at - clock.elapsed()).as_secs()).expect("seconds");
            self.history().set_skew(self.wall.error(truth));
            clock.advance_to(at);
            self.settle(Moment::Timer).await?;
            if next.is_none() {
                return Ok(());
            }
        }
    }

    async fn download(&mut self) -> Result<(), String> {
        let record = self.history().download().await;
        self.place += 1;
        let origin = self.truth();
        let completed_at = record.completed_at.expect("complete").0;
        self.completed(record.id, origin, completed_at);
        self.changed();
        self.settle(Moment::Act).await.map(|_| ())
    }

    fn completed(&mut self, id: JobId, origin: i64, completed_at: i64) {
        let place = self.place;
        self.jobs.push(Tracked {
            id,
            place,
            origin,
            stamped: None,
        });
        let now = self.reading_now();
        self.live
            .iter_mut()
            .for_each(|live| live.completed(place, now, completed_at));
    }

    async fn remove_and_undo(&mut self, nth: usize) -> Result<(), String> {
        if self.jobs.is_empty() {
            return Ok(());
        }
        let job = self.jobs.remove(nth % self.jobs.len());
        let engine = self.history().fixture.engine.clone();
        let removed = engine
            .remove(job.id, Data::KeepFinished)
            .await
            .map_err(|error| format!("remove: {error}"))?;
        let undo = engine
            .keep_for_undo(removed.into_iter().collect())
            .ok_or("nothing to undo")?;
        let restored = engine
            .restore(undo)
            .await
            .map_err(|error| format!("undo: {error}"))?;
        let back = restored.jobs.first().ok_or("nothing came back")?;
        self.live.iter_mut().for_each(|live| live.removed(job.place));
        self.place += 1;
        let completed_at = back.completed_at.expect("complete").0;
        self.completed(back.id, self.truth(), completed_at);
        self.changed();
        self.settle(Moment::Act).await.map(|_| ())
    }

    async fn restart(&mut self, ending: Ending, off: Duration, boot: Boot) -> Result<(), String> {
        // A stop runs no pass, so the bound waits for the next run's.
        self.settled.restarted();
        if ending == Ending::Stop {
            self.history().fixture.engine.stop().await;
            self.settle(Moment::Timer).await?;
        }
        let shutdown = self.wall.reads(self.truth());
        let booted = self.truth() + i64::try_from(off.as_secs()).expect("seconds");
        self.wall = match boot {
            Boot::Kept => self.wall,
            Boot::FlatBattery => self.wall.restored(booted, FIRMWARE),
            Boot::StoodStill => self.wall.restored(booted, shutdown),
            Boot::Ahead(seconds) => self.wall.restored(booted, booted + seconds),
        };
        if let (Some(live), Some(last)) = (self.live.as_ref(), self.last) {
            self.live = Some(live.restarted(last));
        }
        let history = self.history.take().expect("running");
        self.history = Some(history.relaunch(off, self.wall.error(booted)).await);
        self.run += 1;
        self.readings = 0;
        self.settled.restarted();
        self.changed();
        self.settle(Moment::Pass).await.map(|_| ())
    }

    async fn set_policy(&mut self, policy: Retention) -> Result<(), String> {
        if policy == self.policy {
            return Ok(());
        }
        let text = policy.to_string();
        let engine = self.history().fixture.engine.clone();
        let counted = engine
            .count_expired(&text)
            .await
            .map_err(|error| format!("count: {error}"))?;
        self.history().patch(&text).await;
        self.policy = policy;
        self.due.clear();
        self.changed();
        let removed = self.settle(Moment::Pass).await?;
        let counted = usize::try_from(counted.count).expect("a count");
        (removed == counted)
            .then_some(())
            .ok_or_else(|| format!("history.countExpired said {counted}, the pass removed {removed}"))
    }

    fn changed(&mut self) {
        let at = self.history().clock.elapsed();
        self.tally.changed(at);
    }

    /// The wall clock now, as the engine would read it.
    pub fn reading_now(&self) -> Reading {
        let truth = self.truth();
        Reading {
            wall: self.wall.reads(truth),
            at: self.history().clock.since_boot().as_secs(),
            truth,
            run: self.run,
        }
    }
}

/// The jobs stored before the start, at the true times `stored`, each
/// told to `live` too.
fn stored_jobs(stored: Vec<i64>, ids: Vec<JobId>, live: &mut Option<Live>) -> Vec<Tracked> {
    let mut jobs = Vec::new();
    for ((place, origin), id) in (1..).zip(stored).zip(ids) {
        jobs.push(Tracked {
            id,
            place,
            origin,
            stamped: None,
        });
        live.iter_mut().for_each(|live| live.stored(place, origin));
    }
    jobs
}
