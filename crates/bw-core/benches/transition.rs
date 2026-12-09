//! State machine cost per event along a full job lifecycle.

use std::hint::black_box;

use bw_core::job::{Event, State, transition};
use bw_testkit::bench;

const LIFECYCLE: [Event; 6] = [
    Event::SlotGranted,
    Event::ProbeSucceeded,
    Event::BytesComplete,
    Event::Verified,
    Event::SlotGranted,
    Event::Retry,
];

fn main() {
    bench::per_iteration("core/transition", 100_000, || {
        let mut state = State::Queued;
        for event in LIFECYCLE {
            if let Ok((next, effects)) = transition(black_box(state), black_box(event)) {
                black_box(effects);
                state = next;
            }
        }
        black_box(state);
    });
}
