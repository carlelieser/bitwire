//! The wait for the page: a start that shows its window shows it after
//! 10 s on the start's clock if the page has not loaded by then, once.

use std::time::Duration;

use bitwire_desktop::{PAGE_PATIENCE, before_first_appearance, first_appear};
use bw_core::ports::ClockPort;

use super::{Started, hidden, normal};

/// Runs the start's clock until its wait for the page is over; the times
/// it moved to.
fn run_out(started: &Started) -> Vec<Duration> {
    let mut waits = Vec::new();
    let first = started.first();
    let settled = started.clock.run(first.settled(), |wake| waits.push(wake));
    tauri::async_runtime::block_on(settled);
    waits
}

#[test]
fn a_page_not_loaded_by_10_s_shows_the_window_anyway() {
    let started = normal();
    before_first_appearance(started.app.handle());
    assert_eq!(started.raises(), 0);

    let waits = run_out(&started);

    assert_eq!(PAGE_PATIENCE, Duration::from_secs(10));
    assert_eq!(waits, [PAGE_PATIENCE]);
    assert_eq!(started.raises(), 1);
}

#[test]
fn a_page_loaded_at_2_s_shows_the_window_once_and_the_wait_then_does_nothing() {
    let started = normal();
    before_first_appearance(started.app.handle());
    tauri::async_runtime::block_on(started.clock.sleeping(1));
    let (first, mut waits, mut raises) = (started.first(), Vec::new(), Vec::new());
    let loaded_at_2_s = async {
        started.clock.sleep(Duration::from_secs(2)).await;
        first_appear(started.app.handle(), true);
        raises.push(started.raises());
        first.settled().await;
    };

    tauri::async_runtime::block_on(started.clock.run(loaded_at_2_s, |wake| waits.push(wake)));

    assert_eq!(waits, [Duration::from_secs(2), PAGE_PATIENCE]);
    assert_eq!(raises, [1]);
    assert_eq!(started.raises(), 0);
}

#[test]
fn a_hidden_start_keeps_no_wait_and_never_shows_the_window() {
    let started = hidden();
    before_first_appearance(started.app.handle());

    let waits = run_out(&started);

    assert_eq!(waits, Vec::<Duration>::new());
    assert_eq!(started.raises(), 0);
}
