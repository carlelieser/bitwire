//! The engine's one epoch ticker (ADR-0005): while any call is in flight
//! a tick source moves the engine's epoch, and every store yields to the
//! async runtime at each move, so a call's timeout fires even when its
//! guest spends little fuel per unit of time (`memory.copy`, host
//! imports). The source starts with the first call in flight and stops
//! with the last; the timeout itself stays on the injected clock.
//!
//! Wasmtime checks the epoch only at function entries and loop headers,
//! so one instruction (a `memory.copy` of the whole memory) runs to its
//! end; the memory cap bounds how long that is.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use bw_core::ports::ClockPort;
use tokio::task::JoinHandle;
use wasmtime::Engine;

/// How often the engine's tick source moves the epoch.
pub const EPOCH_TICK: Duration = Duration::from_millis(10);

/// The engine's epoch with a count of its ticks, which a store compares
/// with the count it last yielded at: Wasmtime counts the next deadline
/// from the epoch at resume, so a tick that lands while a guest is
/// suspended would otherwise be lost.
#[derive(Clone)]
pub struct Epoch {
    engine: Engine,
    ticks: Arc<AtomicU64>,
}

impl Epoch {
    fn new(engine: Engine) -> Self {
        Self {
            engine,
            ticks: Arc::default(),
        }
    }

    /// Moves the epoch one tick; every guest in a call yields at its next
    /// epoch check.
    pub fn tick(&self) {
        self.ticks.fetch_add(1, Ordering::SeqCst);
        self.engine.increment_epoch();
    }

    pub(super) fn ticks(&self) -> u64 {
        self.ticks.load(Ordering::SeqCst)
    }
}

/// What moves the epoch while calls are in flight; it stops when the
/// handle it returns drops.
pub trait TickSource: Send + Sync {
    fn start(&self, epoch: Epoch) -> Box<dyn Send + Sync>;
}

/// Ticks every [`EPOCH_TICK`] of `clock`, on a task of the runtime.
pub struct ClockTicks(pub Arc<dyn ClockPort>);

struct Aborting(JoinHandle<()>);

impl Drop for Aborting {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl TickSource for ClockTicks {
    fn start(&self, epoch: Epoch) -> Box<dyn Send + Sync> {
        let clock = Arc::clone(&self.0);
        let task = tokio::spawn(async move {
            loop {
                epoch.tick();
                clock.sleep(EPOCH_TICK).await;
            }
        });
        Box::new(Aborting(task))
    }
}

#[derive(Default)]
struct Running {
    calls: usize,
    ticking: Option<Box<dyn Send + Sync>>,
}

#[derive(Clone)]
pub struct Ticker {
    epoch: Epoch,
    source: Arc<dyn TickSource>,
    running: Arc<Mutex<Running>>,
}

impl Ticker {
    pub fn new(engine: Engine, source: Arc<dyn TickSource>) -> Self {
        Self {
            epoch: Epoch::new(engine),
            source,
            running: Arc::default(),
        }
    }

    /// Counts a call in flight until the guard drops. The first ticks at
    /// once, so its guest yields at its first check, and starts the source.
    pub fn enter(&self) -> InFlight {
        let mut running = self.lock();
        running.calls += 1;
        if running.calls == 1 {
            self.epoch.tick();
            running.ticking = Some(self.source.start(self.epoch.clone()));
        }
        InFlight(self.clone())
    }

    pub fn epoch(&self) -> &Epoch {
        &self.epoch
    }

    /// Whether the source runs, which it does only while a call is in flight.
    pub fn is_running(&self) -> bool {
        self.lock().ticking.is_some()
    }

    fn lock(&self) -> MutexGuard<'_, Running> {
        self.running.lock().expect("ticker lock")
    }
}

/// One call in flight; the last to drop stops the source.
pub struct InFlight(Ticker);

impl Drop for InFlight {
    fn drop(&mut self) {
        let mut running = self.0.lock();
        running.calls -= 1;
        if running.calls == 0 {
            running.ticking = None;
        }
    }
}
