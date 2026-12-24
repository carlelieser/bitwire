//! The host's epoch ticker (ADR-0005): while any call is in flight an
//! [`EpochTicker`] moves the engine's epoch, and every store yields to the
//! async runtime at each move, so a call's timeout fires even when its
//! guest spends little fuel per unit of time (`memory.copy`, host
//! imports). The ticker starts with the first call in flight and stops
//! with the last; once the host drops it refuses new calls and stops when
//! the last call already in flight ends. The timeout itself is measured
//! on the injected clock.
//!
//! The engine's ticker is a thread of its own: Tokio fires its timers only
//! when a worker parks, so a ticker on the runtime would stop ticking
//! while guests hold every worker.
//!
//! Wasmtime checks the epoch only at function entries and loop headers,
//! so one instruction (a `memory.copy` of the whole memory) runs to its
//! end; the memory cap bounds how long that is.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use wasmtime::Engine;

/// How often the engine's ticker moves the epoch.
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
    pub fn new(engine: Engine) -> Self {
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

    /// How many times the epoch moved.
    pub fn ticks(&self) -> u64 {
        self.ticks.load(Ordering::SeqCst)
    }
}

/// The port that moves the epoch while calls are in flight: it only
/// ticks, and stops when the handle it returns drops.
pub trait EpochTicker: Send + Sync {
    fn start(&self, epoch: Epoch) -> io::Result<Box<dyn Send + Sync>>;
}

/// Ticks every `interval` on a thread of its own, which exists only while
/// a call is in flight.
pub struct ThreadTicker {
    interval: Duration,
}

impl ThreadTicker {
    pub fn new(interval: Duration) -> Self {
        Self { interval }
    }
}

impl Default for ThreadTicker {
    /// Every [`EPOCH_TICK`], as the engine ticks.
    fn default() -> Self {
        Self::new(EPOCH_TICK)
    }
}

/// How the ticking thread waits before each tick: true to tick, false to
/// stop. The thread parks; the crate's tests count instead.
trait Wait {
    fn wait(&self, every: Duration) -> bool;
}

/// Ticks `epoch` after each wait of `every`, until `wait` says to stop.
fn tick_until_stopped(epoch: &Epoch, wait: &impl Wait, every: Duration) {
    while wait.wait(every) {
        epoch.tick();
    }
}

/// The thread's wait: parked for `every`, or until woken to stop.
struct Parked {
    is_stopped: Arc<AtomicBool>,
}

impl Wait for Parked {
    fn wait(&self, every: Duration) -> bool {
        if self.is_stopped.load(Ordering::SeqCst) {
            return false;
        }
        std::thread::park_timeout(every);
        !self.is_stopped.load(Ordering::SeqCst)
    }
}

/// The ticking thread; dropping it stops the thread and waits for it,
/// which is at once, as the thread is woken from its wait.
struct TickThread {
    is_stopped: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for TickThread {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            // The thread only ticks and waits; it cannot panic.
            let _ = thread.join();
        }
    }
}

impl EpochTicker for ThreadTicker {
    fn start(&self, epoch: Epoch) -> io::Result<Box<dyn Send + Sync>> {
        let is_stopped = Arc::new(AtomicBool::new(false));
        let wait = Parked {
            is_stopped: Arc::clone(&is_stopped),
        };
        let interval = self.interval;
        let thread = std::thread::Builder::new()
            .name("plugin-epoch".to_owned())
            .spawn(move || tick_until_stopped(&epoch, &wait, interval))?;
        Ok(Box::new(TickThread {
            is_stopped,
            thread: Some(thread),
        }))
    }
}

#[derive(Default)]
struct Running {
    calls: usize,
    ticking: Option<Box<dyn Send + Sync>>,
    is_closed: bool,
}

#[derive(Clone)]
pub struct Ticker {
    epoch: Epoch,
    port: Arc<dyn EpochTicker>,
    running: Arc<Mutex<Running>>,
}

impl Ticker {
    pub fn new(engine: Engine, port: Arc<dyn EpochTicker>) -> Self {
        Self {
            epoch: Epoch::new(engine),
            port,
            running: Arc::default(),
        }
    }

    /// Counts a call in flight until the guard drops. The first ticks at
    /// once, so its guest yields at its first check, and starts the
    /// ticker; a ticker that cannot start, or a host that has dropped,
    /// refuses the call.
    pub fn enter(&self) -> io::Result<InFlight> {
        let mut running = self.lock();
        if running.is_closed {
            return Err(io::Error::other("the plugin host has stopped"));
        }
        if running.calls == 0 {
            running.ticking = Some(self.port.start(self.epoch.clone())?);
            self.epoch.tick();
        }
        running.calls += 1;
        Ok(InFlight(self.clone()))
    }

    pub fn epoch(&self) -> &Epoch {
        &self.epoch
    }

    /// Whether the ticker runs, which it does only while a call is in flight.
    pub fn is_running(&self) -> bool {
        self.lock().ticking.is_some()
    }

    /// Refuses every later call; the host calls it as it drops. A call
    /// already in flight keeps its ticks until it ends, bounded by its
    /// timeout, and the last to end stops the ticker.
    pub fn close(&self) {
        let mut running = self.lock();
        running.is_closed = true;
        if running.calls == 0 {
            running.ticking = None;
        }
    }

    fn lock(&self) -> MutexGuard<'_, Running> {
        self.running.lock().expect("ticker lock")
    }
}

/// One call in flight; the last to drop stops the ticker.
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Lets the loop tick `left` times, and keeps what it was asked to wait.
    struct Counted {
        left: RefCell<u32>,
        asked: RefCell<Vec<Duration>>,
    }

    impl Wait for Counted {
        fn wait(&self, every: Duration) -> bool {
            self.asked.borrow_mut().push(every);
            let mut left = self.left.borrow_mut();
            let is_ticking = *left > 0;
            *left = left.saturating_sub(1);
            is_ticking
        }
    }

    #[test]
    fn the_loop_ticks_after_each_wait_until_told_to_stop() {
        let epoch = Epoch::new(Engine::default());
        let wait = Counted {
            left: RefCell::new(3),
            asked: RefCell::default(),
        };

        tick_until_stopped(&epoch, &wait, EPOCH_TICK);

        assert_eq!(epoch.ticks(), 3);
        assert_eq!(*wait.asked.borrow(), vec![EPOCH_TICK; 4]);
    }

    #[test]
    fn the_thread_s_wait_goes_on_until_it_is_stopped() {
        let is_stopped = Arc::new(AtomicBool::new(false));
        let wait = Parked {
            is_stopped: Arc::clone(&is_stopped),
        };

        let goes_on = wait.wait(Duration::ZERO);
        is_stopped.store(true, Ordering::SeqCst);
        let goes_on_stopped = wait.wait(Duration::ZERO);

        assert!(goes_on, "an unstopped wait ticks again");
        assert!(!goes_on_stopped, "a stopped wait ends the loop");
    }
}
