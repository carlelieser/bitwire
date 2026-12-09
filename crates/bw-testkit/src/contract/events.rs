//! `EventSink`: `publish` never blocks, even with nobody reading.

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{DomainEvent, EventSink};

/// More events than any subscriber buffer holds (§9.4 bounds them at 1,024).
const BURST: u64 = 10_000;

pub fn run(sink: &dyn EventSink) {
    publishing_a_burst_returns(sink);
}

fn publishing_a_burst_returns(sink: &dyn EventSink) {
    let queue = QueueId::from_parts(0, 0);
    for n in 0..BURST {
        let job = JobId::from_parts(n, u128::from(n));
        sink.publish(DomainEvent::JobAdded { job, queue });
    }
}
