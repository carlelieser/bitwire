//! An epoch ticker the test moves: it ticks only when told, so each yield
//! a test waits for follows a tick it delivered. It shows whether the host
//! holds it started, and can be told to refuse to start.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bw_plugin_host::host::{Epoch, EpochTicker};

#[derive(Clone, Default)]
pub struct ManualTicker {
    epoch: Arc<Mutex<Option<Epoch>>>,
    /// Alive while the host holds the ticker started.
    started: Arc<Mutex<Option<Arc<()>>>>,
    is_refusing: Arc<AtomicBool>,
}

impl ManualTicker {
    /// Moves the epoch one tick, as the engine's thread does only while
    /// the host holds the ticker started.
    pub fn tick(&self) {
        assert!(self.is_running(), "the host holds no ticker started");
        let epoch = self.epoch.lock().expect("ticker lock");
        epoch.as_ref().expect("a call is in flight").tick();
    }

    /// Whether the handle the host was given at the last start still lives.
    pub fn is_running(&self) -> bool {
        let started = self.started.lock().expect("ticker lock");
        started.as_ref().is_some_and(|alive| Arc::strong_count(alive) > 1)
    }

    /// Makes every later start fail, or succeed again.
    pub fn refuse(&self, is_refusing: bool) {
        self.is_refusing.store(is_refusing, Ordering::SeqCst);
    }
}

impl EpochTicker for ManualTicker {
    fn start(&self, epoch: Epoch) -> std::io::Result<Box<dyn Send + Sync>> {
        if self.is_refusing.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("the test refuses to tick"));
        }
        *self.epoch.lock().expect("ticker lock") = Some(epoch);
        let alive = Arc::new(());
        *self.started.lock().expect("ticker lock") = Some(Arc::clone(&alive));
        Ok(Box::new(alive))
    }
}
