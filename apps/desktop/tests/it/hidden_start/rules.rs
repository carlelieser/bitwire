//! The tray watch's rules, with no window, bus or task: what a session-bus
//! signal means, and when a window hidden in the tray comes back. They
//! hold on every system, the Linux bus code only feeding them.

use std::time::{Duration, Instant};

use bitwire_desktop::SHOWING_PATIENCE;
use bitwire_desktop::tray_host::{Heard, SIGNALS, heard};
use bitwire_desktop::tray_watch::Watch;
use bw_core::ports::ClockPort;

use crate::clock::ManualClock;

#[test]
fn a_watcher_leaving_is_no_host_and_any_other_change_is_asked_again() {
    assert_eq!(heard("NameOwnerChanged", Some("")), Some(Heard::Gone));
    assert_eq!(heard("NameOwnerChanged", None), Some(Heard::Gone));
    assert_eq!(heard("NameOwnerChanged", Some(":1.42")), Some(Heard::AskAgain));
    assert_eq!(heard("StatusNotifierHostRegistered", None), Some(Heard::AskAgain));
    assert_eq!(
        heard("StatusNotifierHostUnregistered", None),
        Some(Heard::AskAgain)
    );
    assert_eq!(heard("StatusNotifierItemRegistered", None), None);
}

#[test]
fn the_watchers_properties_changing_is_asked_again_and_decides_nothing() {
    assert_eq!(heard("PropertiesChanged", None), Some(Heard::AskAgain));
}

#[test]
fn the_watch_listens_for_the_watchers_name_its_hosts_and_its_properties_only() {
    assert_eq!(
        SIGNALS,
        [
            "NameOwnerChanged",
            "StatusNotifierHostRegistered",
            "StatusNotifierHostUnregistered",
            "PropertiesChanged",
        ]
    );
    assert_eq!(heard("StatusNotifierItemUnregistered", None), None);
}

/// A fixed time to count from: a manual clock's start.
fn origin() -> Instant {
    ManualClock::new().now()
}

/// A window hidden in the tray at `at`, with a host there or not.
fn hidden_at(at: Instant, is_host: Option<bool>) -> Watch {
    let mut watch = Watch::default();
    if let Some(is_host) = is_host {
        watch.told(is_host, at);
    }
    watch.hidden(at);
    watch
}

#[test]
fn a_window_hidden_with_no_host_known_to_be_there_waits_10_s() {
    let at = origin();

    assert_eq!(hidden_at(at, None).deadline(), Some(at + SHOWING_PATIENCE));
    assert_eq!(hidden_at(at, Some(false)).deadline(), Some(at + SHOWING_PATIENCE));
    assert_eq!(hidden_at(at, Some(true)).deadline(), None);
}

#[test]
fn the_wait_counts_from_the_first_time_no_host_was_there_and_ends_when_one_is() {
    let at = origin();
    let mut watch = hidden_at(at, Some(false));

    watch.told(false, at + Duration::from_secs(5));
    assert_eq!(watch.deadline(), Some(at + SHOWING_PATIENCE));
    watch.told(true, at + Duration::from_secs(6));
    assert_eq!(watch.deadline(), None);
    watch.told(false, at + Duration::from_secs(7));
    assert_eq!(
        watch.deadline(),
        Some(at + Duration::from_secs(7) + SHOWING_PATIENCE)
    );
}

#[test]
fn the_window_comes_back_once_its_wait_is_over_and_only_then() {
    let at = origin();
    let mut watch = hidden_at(at, None);

    assert!(!watch.is_over(at + Duration::from_secs(9)));
    assert!(watch.is_over(at + SHOWING_PATIENCE));
    assert!(!watch.is_over(at + SHOWING_PATIENCE));
    assert_eq!(watch.deadline(), None);
}

#[test]
fn a_shown_window_waits_for_nothing_whatever_the_host_does() {
    let at = origin();
    let mut watch = hidden_at(at, None);

    watch.shown();
    assert_eq!(watch.deadline(), None);
    watch.told(false, at + Duration::from_secs(1));
    assert_eq!(watch.deadline(), None);
    assert!(!watch.is_over(at + SHOWING_PATIENCE));
}
