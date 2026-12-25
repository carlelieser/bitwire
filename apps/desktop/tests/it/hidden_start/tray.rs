//! The window hidden in the tray and the tray host (A-73): a hidden start
//! asks the host within the 10 s; with one it stays hidden and nothing
//! waits; with none, or once the host goes, while the window is hidden
//! there, the window comes back 10 s later unless a host is there by then.

use std::time::Duration;

use bitwire_desktop::activation::Given;
use bitwire_desktop::{SHOWING_PATIENCE, on_first_load, on_second_start, toggle};
use bw_core::ports::ClockPort;

use super::{block_on, hidden, normal, start};
use crate::activation::fakes::{START, Told, arguments, presented};

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[test]
fn a_hidden_start_with_no_tray_host_for_10_s_shows_the_window() {
    let started = hidden();
    let at_setup = started.clock.now();
    started.set_up_without_tray();
    assert_eq!(started.tray_deadline(), Some(at_setup + SHOWING_PATIENCE));

    let waits = started.run_out();

    assert_eq!(waits, [SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!(started.tray_deadline(), None);
    assert!(started.dock_is_shown());
}

#[test]
fn a_tray_host_that_comes_at_3_s_keeps_a_hidden_start_hidden() {
    let started = hidden();
    started.set_up(&[(0, false), (3, true)]);

    let waits = started.run_out();

    assert_eq!(waits, [seconds(3)]);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    assert!(started.first().is_hidden_pending());
    assert!(!started.dock_is_shown());
}

#[test]
fn a_tray_host_there_at_setup_keeps_a_hidden_start_hidden_with_no_wait() {
    let started = hidden();
    started.set_up_with_tray();

    let waits = started.run_out();

    assert_eq!(waits, Vec::<Duration>::new());
    assert_eq!(started.tray_deadline(), None);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    assert!(started.first().is_hidden_pending());
}

#[test]
fn a_tray_host_that_never_answers_at_setup_shows_a_hidden_start_at_10_s() {
    let started = hidden();
    started.set_up(&[]);

    let waits = started.run_out();

    assert_eq!(waits, [SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
}

#[test]
fn a_tray_host_leaving_at_4_s_shows_the_hidden_window_at_14_s() {
    let started = hidden();
    started.set_up(&[(0, true), (4, false)]);

    let waits = started.run_out();

    assert_eq!(waits, [seconds(4), seconds(14)]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert!(started.dock_is_shown());
}

#[test]
fn a_tray_host_leaving_and_back_within_10_s_keeps_the_window_hidden() {
    let started = hidden();
    started.set_up(&[(0, true), (4, false), (9, true)]);

    let waits = started.run_out();

    assert_eq!(waits, [seconds(4), seconds(9)]);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    assert_eq!(started.tray_deadline(), None);
}

#[test]
fn a_tray_host_leaving_while_the_window_is_shown_does_nothing() {
    let started = normal();
    started.set_up(&[(0, true), (4, false)]);
    on_first_load(started.app.handle());
    assert_eq!(started.activator.told(), [presented("main", None)]);

    let waits = started.run_out();

    assert_eq!(waits, [seconds(4), SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    assert_eq!(started.tray_deadline(), None);
}

#[test]
fn a_window_shown_by_a_second_start_stays_shown_when_the_host_leaves() {
    let started = hidden();
    started.set_up(&[(0, true), (4, false)]);
    on_second_start(started.app.handle(), arguments(&[START]));
    drop(started.activator.told());

    let waits = started.run_out();

    assert_eq!(waits, [seconds(4)]);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
}

#[test]
fn a_window_the_person_hid_in_the_tray_comes_back_10_s_after_its_host_leaves() {
    let started = normal();
    started.set_up(&[(0, true), (5, false)]);
    on_first_load(started.app.handle());
    toggle(started.app.handle());
    drop(started.activator.told());

    let waits = started.run_out();

    assert_eq!(waits, [seconds(5), SHOWING_PATIENCE, seconds(15)]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
    let lines = started.activator.lines();
    assert!(
        lines
            .last()
            .is_some_and(|line| line.contains(" trigger=tray_lost ")),
        "{lines:?}"
    );
    assert!(started.dock_is_shown());
}

#[test]
fn a_hidden_start_with_no_tray_host_comes_back_as_its_first_showing_with_its_token() {
    let started = start(true, Given::Token("launcher-token".to_owned()));
    started.set_up_without_tray();

    let waits = started.run_out();

    assert_eq!(waits, [SHOWING_PATIENCE]);
    assert_eq!(
        started.activator.told(),
        [presented("main", Some("launcher-token"))]
    );
    let lines = started.activator.lines();
    assert!(
        lines.last().is_some_and(|line| line.contains(" trigger=start ")),
        "{lines:?}"
    );
}

#[test]
fn the_wait_counts_from_the_first_no_host_however_often_that_is_told() {
    let started = hidden();
    started.set_up(&[(0, false), (5, false)]);

    let waits = started.run_out();

    assert_eq!(waits, [seconds(5), SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
}

#[test]
fn a_window_hidden_once_the_watch_knows_no_host_and_is_idle_comes_back_10_s_later() {
    let started = normal();
    started.set_up(&[(0, false)]);
    on_first_load(started.app.handle());
    block_on(started.clock.run(started.clock.sleep(seconds(1)), |_| {}));
    toggle(started.app.handle());
    drop(started.activator.told());

    let waits = started.run_out();

    assert_eq!(waits, [SHOWING_PATIENCE, seconds(11)]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
    let lines = started.activator.lines();
    assert!(
        lines
            .last()
            .is_some_and(|line| line.contains(" trigger=tray_lost ")),
        "{lines:?}"
    );
}
