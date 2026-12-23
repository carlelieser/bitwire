//! One sequence: build a world, take its steps, and check every invariant
//! after each; then open every gate and check what must hold at rest.

use std::sync::{Arc, Mutex};

use bw_core::job::{PauseReason, State};
use bw_core::ports::DomainEvent;

use super::calls::{Calls, Expected, Kind, Reply};
use super::describe::{Names, job_name};
use super::draws::Scene;
use super::invariants;
use super::oracle::Oracle;
use super::replies;
use super::rng::Draw;
use super::steps::{self, Gates, Step};
use super::world::World;
use crate::support::idle;

/// Steps per sequence.
pub const STEPS: usize = 40;
/// Rounds of letting the engine run before a call that has not ended is a hang.
const DRAIN_ROUNDS: usize = 8;

pub struct Model {
    oracle: Oracle,
    calls: Calls,
    gates: Gates,
    /// Events once the stop returned; none may add or remove a job after.
    stopped_at: Option<usize>,
}

/// Runs the sequence `seed` draws; each step is written to `log` as it is taken.
pub async fn run(seed: u64, log: Arc<Mutex<Vec<String>>>) -> Result<(), String> {
    fastrand::seed(seed);
    let mut draw = Draw::new(seed);
    let world = World::build(&mut draw).await;
    let listed = world.listed().await;
    let window = std::time::Duration::from_secs(60);
    let mut model = Model {
        oracle: Oracle::new(&listed, world.events.events().len(), window),
        calls: Calls::default(),
        gates: Gates::default(),
        stopped_at: None,
    };
    let mut names = Names::default();
    let legend: Vec<String> = world
        .jobs
        .iter()
        .map(|(id, _)| format!("{}={id}", job_name(&world, *id)))
        .collect();
    log.lock()
        .expect("log")
        .push(format!("jobs {}", legend.join(" ")));
    for _ in 0..STEPS {
        let step = model.scene(&world).draw(&mut draw);
        log.lock().expect("log").push(names.step(&world, &step));
        model.take(&world, &step).await?;
    }
    log.lock().expect("log").push("(drain)".to_owned());
    model.drain(&world).await
}

/// How long, in paused time, the checks may wait for the engine.
const STUCK_AFTER: std::time::Duration = std::time::Duration::from_secs(3600);

impl Model {
    fn scene<'a>(&'a self, world: &'a World) -> Scene<'a> {
        Scene {
            world,
            oracle: &self.oracle,
            calls: &self.calls,
            gates: &self.gates,
        }
    }

    async fn take(&mut self, world: &World, step: &Step) -> Result<(), String> {
        let step = self.begin(world, step);
        steps::apply(world, &mut self.calls, &mut self.gates, &step);
        idle().await;
        // Paused time reaches this only once every task waits on another.
        let checked = tokio::time::timeout(STUCK_AFTER, self.observe(world)).await;
        checked.unwrap_or_else(|_| Err("the checks never finished: a lock is held for good".to_owned()))
    }

    /// The step as the model starts it: every call on a removal counts
    /// as touching it, and a restore that begins alone on one surely open
    /// pins it and knows what to expect.
    fn begin(&mut self, world: &World, step: &Step) -> Step {
        let now = world.clock.elapsed();
        let is_alone = |undo| !self.calls.touches(undo);
        let (undo, hold) = match step {
            Step::Remove { into: Some(undo), .. } => (*undo, None),
            Step::Restore { undo, hold, .. } => (*undo, Some(*hold)),
            _ => return step.clone(),
        };
        let is_alone = is_alone(undo);
        let oracle = &mut self.oracle;
        let Some(found) = oracle.undos.iter().find(|one| one.id == undo).cloned() else {
            return step.clone();
        };
        let is_open = oracle.is_surely_open(&found, now);
        let touched = oracle.undo_mut(undo).map(|one| {
            one.touched += 1;
            one.pinned += usize::from(hold.is_some() && is_alone && is_open);
            one.touched
        });
        let expected = touched.filter(|_| is_alone && is_open).map(|touched| Expected {
            held: found.held,
            touched,
        });
        match hold {
            Some(hold) => Step::Restore { undo, hold, expected },
            None => step.clone(),
        }
    }

    /// Replays the events, learns from the calls that ended, and checks
    /// every invariant.
    async fn observe(&mut self, world: &World) -> Result<(), String> {
        let now = world.clock.elapsed();
        let events = world.events.events();
        self.after_stop(&events)?;
        self.oracle.replay(&events, &self.calls, now)?;
        for ended in self.calls.take_ended().await {
            self.note_stop(&ended, events.len());
            self.gates.has_refused &= self.gates.is_refusing;
            replies::learn(&mut self.oracle, ended, now)?;
        }
        let listed = world.listed().await;
        for job in listed {
            self.oracle.last_seen.insert(job.id, job);
        }
        invariants::check(world, &self.oracle, &self.calls, &self.gates).await
    }

    fn note_stop(&mut self, ended: &super::calls::Ended, events: usize) {
        if matches!(ended, super::calls::Ended::Answered(Kind::Stop, Reply::Stopped)) {
            self.stopped_at = Some(events);
        }
    }

    /// I9: once the stop returned, no batch adds or removes a job. Run
    /// before the replay, while the removed jobs are still known.
    fn after_stop(&self, events: &[DomainEvent]) -> Result<(), String> {
        let Some(at) = self.stopped_at else {
            return Ok(());
        };
        // An add may finish after the stop; a restore may not.
        let is_batch = |event: &&DomainEvent| match event {
            DomainEvent::JobAdded { job, .. } => self.oracle.gone.contains_key(job),
            DomainEvent::JobRemoved { .. } => true,
            _ => false,
        };
        match events[at..].iter().find(is_batch) {
            Some(event) => Err(format!("I9: {event:?} after the stop returned")),
            None => Ok(()),
        }
    }

    /// Opens every gate and lets every call end; a call that never does is
    /// a hang. Then checks what must hold at rest (I5, I8).
    async fn drain(&mut self, world: &World) -> Result<(), String> {
        world.port.accept_batches();
        self.gates.is_refusing = false;
        for _ in 0..DRAIN_ROUNDS {
            let release = Step::Release;
            steps::apply(world, &mut self.calls, &mut self.gates, &release);
            idle().await;
            self.observe(world).await?;
        }
        if !self.calls.is_empty() {
            let kinds: Vec<&Kind> = self.calls.live.iter().map(|call| &call.kind).collect();
            return Err(format!("calls never returned with every gate open: {kinds:?}"));
        }
        if self.gates.is_stopping {
            return Ok(());
        }
        if self.gates.has_refused {
            // The store refused something with no call since to look again.
            world.engine.resume_jobs(&[]).await.expect("a look");
            self.gates.has_refused = false;
            idle().await;
            self.observe(world).await?;
        }
        unmarked(world).await
    }
}

/// I8: no mark outlives its batch: every job the person paused resumes.
async fn unmarked(world: &World) -> Result<(), String> {
    let listed = world.listed().await;
    let paused = listed.iter().filter(|job| {
        matches!(
            job.state,
            State::Paused {
                reason: PauseReason::User,
                ..
            }
        )
    });
    let ids: Vec<_> = paused.map(|job| job.id).collect();
    let resumed = world.engine.resume_jobs(&ids).await.expect("resume");
    match resumed.skipped.first() {
        Some(skipped) => Err(format!("I8: {skipped:?} once every call ended")),
        None => Ok(()),
    }
}
