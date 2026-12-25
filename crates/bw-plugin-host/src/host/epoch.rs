//! Ticks while a call is in flight, so its timeout fires even when the guest
//! spends little fuel (`memory.copy`, host imports). A thread of its own:
//! Tokio fires timers only when a worker parks, and guests may hold them all.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use wasmtime::Engine;

pub const EPOCH_TICK: Duration = Duration::from_millis(10);

/// Wasmtime counts the next deadline from the epoch at resume, so a tick
/// landing while a guest is suspended would be lost without this count.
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

    pub fn tick(&self) {
        self.ticks.fetch_add(1, Ordering::SeqCst);
        self.engine.increment_epoch();
    }

    pub fn ticks(&self) -> u64 {
        self.ticks.load(Ordering::SeqCst)
    }
}

/// Ticking stops when the returned handle drops.
pub trait EpochTicker: Send + Sync {
    fn start(&self, epoch: Epoch) -> io::Result<Box<dyn Send + Sync>>;
}

pub struct ThreadTicker {
    interval: Duration,
}

impl ThreadTicker {
    pub fn new(interval: Duration) -> Self {
        Self { interval }
    }
}

impl Default for ThreadTicker {
    fn default() -> Self {
        Self::new(EPOCH_TICK)
    }
}

trait Wait {
    fn wait(&self, every: Duration) -> bool;
}

fn tick_until_stopped(epoch: &Epoch, wait: &impl Wait, every: Duration) {
    while wait.wait(every) {
        epoch.tick();
    }
}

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

    /// The first call ticks at once so its guest yields at its first check.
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

    pub fn is_running(&self) -> bool {
        self.lock().ticking.is_some()
    }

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
