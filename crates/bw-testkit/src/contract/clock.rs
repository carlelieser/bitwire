//! `ClockPort`: monotonic time and time since boot never go back, and
//! `sleep` lasts at least as long as asked.

use std::time::Duration;

use bw_core::ports::ClockPort;

const NAP: Duration = Duration::from_millis(20);

pub async fn run(clock: &dyn ClockPort) {
    monotonic_time_never_decreases(clock);
    time_since_boot_never_decreases(clock);
    sleep_lasts_at_least_its_duration(clock).await;
}

fn monotonic_time_never_decreases(clock: &dyn ClockPort) {
    let mut previous = clock.now();
    for _ in 0..1_000 {
        let next = clock.now();
        assert!(next >= previous, "ClockPort::now went backwards");
        previous = next;
    }
}

fn time_since_boot_never_decreases(clock: &dyn ClockPort) {
    let mut previous = clock.since_boot();
    for _ in 0..1_000 {
        let next = clock.since_boot();
        assert!(next >= previous, "ClockPort::since_boot went backwards");
        previous = next;
    }
}

async fn sleep_lasts_at_least_its_duration(clock: &dyn ClockPort) {
    let before = clock.now();
    clock.sleep(NAP).await;
    let slept = clock.now().duration_since(before);
    assert!(slept >= NAP, "ClockPort::sleep({NAP:?}) returned after {slept:?}");
}
