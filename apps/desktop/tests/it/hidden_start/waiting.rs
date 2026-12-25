//! The wait for the page: a start that shows its window shows it 10 s
//! after setup on the start's clock if the page has not loaded by then,
//! once.

use std::time::Duration;

use bitwire_desktop::{SHOWING_PATIENCE, first_appear};
use bw_core::ports::ClockPort;

use super::{block_on, hidden, normal};
use crate::activation::fakes::{Told, presented};

#[test]
fn a_page_not_loaded_by_10_s_shows_the_window_anyway() {
    let started = normal();
    started.set_up_with_tray();
    assert_eq!(started.deadline(), Some(started.clock.now() + SHOWING_PATIENCE));
    assert_eq!(started.activator.told(), Vec::<Told>::new());

    let waits = started.run_out();

    assert_eq!(SHOWING_PATIENCE, Duration::from_secs(10));
    assert_eq!(waits, [SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
}

/// The wait's task runs only once the test's own future waits, on a
/// runtime of one thread: the clock is at 2 s by the time the task first
/// reads it, so a wait counted from then, not from setup, ends at 12 s.
#[test]
fn a_page_loaded_at_2_s_shows_the_window_once_and_the_wait_still_ends_10_s_after_setup() {
    let started = normal();
    started.set_up_with_tray();
    let at_setup = started.clock.now();
    assert_eq!(started.deadline(), Some(at_setup + SHOWING_PATIENCE));
    let (first, mut waits, mut told) = (started.first(), Vec::new(), Vec::new());
    let loaded_at_2_s = async {
        started.clock.sleep(Duration::from_secs(2)).await;
        first_appear(started.app.handle(), true);
        told.push(started.activator.told());
        first.settled().await;
    };

    block_on(started.clock.run(loaded_at_2_s, |wake| waits.push(wake)));

    assert_eq!(waits, [Duration::from_secs(2), SHOWING_PATIENCE]);
    assert_eq!(told, [[presented("main", None)]]);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
}

#[test]
fn a_hidden_start_keeps_no_wait_for_its_page() {
    let started = hidden();
    started.set_up_with_tray();

    let waits = started.run_out();

    assert_eq!(waits, Vec::<Duration>::new());
    assert_eq!(started.deadline(), None);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
}
