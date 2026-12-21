use std::sync::Mutex;

use bw_core::ports::{DomainEvent, EventSink};
use tokio::sync::watch;

use super::Changes;

/// Keeps every published event, in order.
#[derive(Debug, Default)]
pub struct RecordingSink {
    events: Mutex<Vec<DomainEvent>>,
    published: Changes,
}

impl RecordingSink {
    pub fn events(&self) -> Vec<DomainEvent> {
        self.events.lock().expect("sink lock").clone()
    }

    /// Sees every event published after this call.
    pub fn published(&self) -> watch::Receiver<u64> {
        self.published.subscribe()
    }
}

impl EventSink for RecordingSink {
    fn publish(&self, event: DomainEvent) {
        self.events.lock().expect("sink lock").push(event);
        self.published.report();
    }
}
