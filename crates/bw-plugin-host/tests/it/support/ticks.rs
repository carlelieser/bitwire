//! A tick source the test moves: it ticks only when told, so each yield a
//! test waits for follows a tick it delivered.

use std::sync::{Arc, Mutex};

use bw_plugin_host::host::{Epoch, TickSource};

#[derive(Clone, Default)]
pub struct ManualTicks {
    epoch: Arc<Mutex<Option<Epoch>>>,
}

impl ManualTicks {
    /// Moves the epoch one tick; the source must have started.
    pub fn tick(&self) {
        let epoch = self.epoch.lock().expect("ticks lock");
        epoch.as_ref().expect("a call is in flight").tick();
    }
}

impl TickSource for ManualTicks {
    fn start(&self, epoch: Epoch) -> std::io::Result<Box<dyn Send + Sync>> {
        *self.epoch.lock().expect("ticks lock") = Some(epoch);
        Ok(Box::new(()))
    }
}
