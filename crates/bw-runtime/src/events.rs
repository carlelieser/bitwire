use bw_core::ports::{DomainEvent, EventSink};
use tokio::sync::broadcast;

/// Each subscriber's buffer; a subscriber that falls further behind loses
/// the oldest events and must resync (ARCHITECTURE §9.4).
const SUBSCRIBER_BUFFER: usize = 1_024;

/// Fans domain events out to every subscriber without blocking the publisher.
#[derive(Clone, Debug)]
pub struct BroadcastEvents {
    sender: broadcast::Sender<DomainEvent>,
}

impl BroadcastEvents {
    pub fn new() -> Self {
        Self {
            sender: broadcast::Sender::new(SUBSCRIBER_BUFFER),
        }
    }

    /// Events published from now on. A lagging receiver reports how many it missed.
    pub fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.sender.subscribe()
    }
}

impl Default for BroadcastEvents {
    fn default() -> Self {
        Self::new()
    }
}

impl EventSink for BroadcastEvents {
    fn publish(&self, event: DomainEvent) {
        // `send` fails only when nobody subscribes, and then nobody misses the event.
        let _ = self.sender.send(event);
    }
}
