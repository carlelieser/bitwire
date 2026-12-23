//! One sequence: build a world, take its steps, and after each read the
//! ledger, learn from it, and check every invariant; then drain and check
//! what must hold at rest.

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::calls::Calls;
use super::coverage::Coverage;
use super::describe;
use super::draws::Scene;
use super::invariants;
use super::oracle::Oracle;
use super::rng::Draw;
use super::steps::{self, Step};
use super::world::World;
use crate::support::idle;

/// Steps per sequence.
pub const STEPS: usize = 40;
/// How long, in paused time, a step's checks may wait before it is a hang.
const STUCK_AFTER: Duration = Duration::from_secs(3600);

pub struct Model {
    pub oracle: Oracle,
    pub calls: Calls,
    log: Arc<Mutex<Vec<String>>>,
}

/// Runs the sequence `seed` draws; each step is written to `log` as it is
/// taken. What it covered, or why it failed.
pub async fn run(seed: u64, log: Arc<Mutex<Vec<String>>>) -> Result<Coverage, String> {
    fastrand::seed(seed);
    let mut draw = Draw::new(seed);
    let world = World::build(&mut draw, seed).await;
    let mut model = Model {
        oracle: Oracle::new(Arc::clone(&world.disk.inner), world.is_case_insensitive),
        calls: Calls::default(),
        log,
    };
    model.note(format!("jobs {}", describe::jobs(&world)));
    model.learn(&world)?;
    // The client connects once the world is built.
    model.oracle.mirror.connect(&model.oracle.rows);
    model.observe(&world).await?;
    let outcome = model.steps(&world, &mut draw).await;
    if outcome.is_err() && std::env::var(super::REPLAY).is_ok() {
        for noted in world.ledger.since(0) {
            let line = describe::named(&world, &model.oracle, format!("{:?} {:?}", noted.at, noted.entry));
            drop(writeln!(std::io::stderr().lock(), "LEDGER {line}"));
        }
    }
    outcome.map_err(|failure| describe::named(&world, &model.oracle, failure))?;
    Ok(model.oracle.coverage)
}

impl Model {
    async fn steps(&mut self, world: &World, draw: &mut Draw) -> Result<(), String> {
        for _ in 0..STEPS {
            let scene = Scene {
                world,
                oracle: &self.oracle,
                has_calls: !self.calls.is_empty(),
            };
            let step = scene.draw(draw);
            self.take(world, &step).await?;
        }
        self.note("(drain)".to_owned());
        self.drain(world).await
    }

    fn note(&self, line: String) {
        self.log.lock().expect("log").push(line);
    }

    pub async fn take(&mut self, world: &World, step: &Step) -> Result<(), String> {
        self.note(describe::step(world, &self.oracle, step));
        self.oracle.before(world, step);
        steps::apply(world, (&mut self.calls, &mut self.oracle), step).await;
        idle().await;
        // Paused time reaches this only once every task waits on another.
        let checked = tokio::time::timeout(STUCK_AFTER, self.observe(world)).await;
        checked.unwrap_or_else(|_| Err("the checks never finished: a lock is held for good".to_owned()))
    }

    /// Reads the ledger since the last look and checks every invariant; a
    /// process whose stop returned ends.
    async fn observe(&mut self, world: &World) -> Result<(), String> {
        self.learn(world)?;
        if world.fence().is_some_and(|fence| !fence.is_alive()) {
            world.end();
            self.calls.drop_all();
            self.learn(world)?;
        }
        let is_stop_live = self
            .calls
            .live()
            .any(|(_, kind)| matches!(kind, super::calls::Kind::Stop));
        invariants::check(world, &self.oracle, is_stop_live)
    }

    fn learn(&mut self, world: &World) -> Result<(), String> {
        world.disk.note_ops();
        let entries = world.ledger.since(self.oracle.seen);
        self.oracle.learn(&entries, &mut self.calls)
    }
}
