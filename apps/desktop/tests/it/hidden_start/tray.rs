//! A hidden start and the tray host (A-73): with a host at setup it stays
//! hidden and arms no wait; with none it waits 10 s for one on the start's
//! clock, staying hidden if one comes and showing the window if none does.

use std::time::Duration;

use bitwire_desktop::SHOWING_PATIENCE;
use bw_core::ports::ClockPort;

use super::{NEVER, hidden};
use crate::activation::fakes::{Told, presented};

#[test]
fn a_hidden_start_with_no_tray_host_for_10_s_shows_the_window() {
    let started = hidden();
    let at_setup = started.clock.now();
    started.set_up(false, NEVER);

    let waits = started.run_out();

    assert_eq!(waits, [SHOWING_PATIENCE]);
    assert_eq!(started.deadline(), Some(at_setup + SHOWING_PATIENCE));
    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert!(started.dock_is_shown());
}

#[test]
fn a_tray_host_that_comes_at_3_s_keeps_a_hidden_start_hidden() {
    let started = hidden();
    started.set_up(false, Duration::from_secs(3));

    let waits = started.run_out();

    assert_eq!(waits, [Duration::from_secs(3)]);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    assert!(!started.first().is_hidden_pending());
    assert!(!started.dock_is_shown());
}

#[test]
fn a_tray_host_there_at_setup_keeps_a_hidden_start_hidden_with_no_wait() {
    let started = hidden();
    started.set_up_with_tray();

    let waits = started.run_out();

    assert_eq!(waits, Vec::<Duration>::new());
    assert_eq!(started.deadline(), None);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    assert!(!started.first().is_hidden_pending());
}
