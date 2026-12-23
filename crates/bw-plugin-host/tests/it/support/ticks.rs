//! A tick source the test moves: it ticks only when told, so each yield a
//! test waits for follows a tick it delivered.

use std::sync::{Arc, Mutex};

use bw_plugin_host::host::{Epoch, EpochTicker};

#[derive(Clone, Default)]
pub struct ManualTicker {
    epoch: Arc<Mutex<Option<Epoch>>>,
}

impl ManualTicker {
    /// Moves the epoch one tick; the source must have started.
    pub fn tick(&self) {
        let epoch = self.epoch.lock().expect("ticks lock");
        epoch.as_ref().expect("a call is in flight").tick();
    }
}

impl EpochTicker for ManualTicker {
    fn start(&self, epoch: Epoch) -> std::io::Result<Box<dyn Send + Sync>> {
        *self.epoch.lock().expect("ticks lock") = Some(epoch);
        Ok(Box::new(()))
    }
}
