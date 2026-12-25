//! The first showing: whether it shows, with what token, what it writes,
//! that it asks for no attention, and what the page load does.

use std::sync::atomic::Ordering;
use std::time::Duration;

use bitwire_desktop::activation::{Activator, Given};
use bitwire_desktop::{first_appear, is_main_open, on_first_load};
use tauri::Manager;
use tauri::test::MockRuntime;

use super::{Started, block_on, hidden, normal, start};
use crate::activation::fakes::{Told, presented};

/// What the main window was told once its first showing ran, on a desktop
/// with a tray or without.
fn told_on_first_showing(started: &Started, has_tray: bool) -> Vec<Told> {
    first_appear(started.app.handle(), has_tray);
    started.activator.told()
}

#[test]
fn a_normal_start_shows_the_main_window_and_asks_for_no_attention() {
    assert_eq!(told_on_first_showing(&normal(), true), [presented("main", None)]);
    assert_eq!(told_on_first_showing(&normal(), false), [presented("main", None)]);
}

#[test]
fn a_hidden_start_with_a_tray_leaves_the_main_window_hidden() {
    assert_eq!(told_on_first_showing(&hidden(), true), Vec::<Told>::new());
}

#[test]
fn a_hidden_start_with_no_tray_shows_the_main_window() {
    assert_eq!(told_on_first_showing(&hidden(), false), [presented("main", None)]);
}

#[test]
fn the_first_showing_carries_the_starts_token_and_checks_no_focus_later() {
    let started = start(false, Given::Token("launcher-token".to_owned()));
    let told = told_on_first_showing(&started, true);
    let mut waits: Vec<Duration> = Vec::new();

    let activations = started.app.state::<Activator<MockRuntime>>();
    let settled = started.clock.run(activations.settled(), |wake| waits.push(wake));
    block_on(settled);

    assert_eq!(told, [presented("main", Some("launcher-token"))]);
    assert_eq!(waits, Vec::<Duration>::new());
    assert_eq!(started.activator.told(), Vec::<Told>::new());
}

#[test]
fn the_first_showing_writes_its_line_as_the_start_with_the_token_as_given() {
    for (given, token) in [(Given::None, "false"), (Given::Rejected, "rejected")] {
        let started = start(false, given);
        first_appear(started.app.handle(), true);

        let lines = started.activator.lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains(" trigger=start "), "{}", lines[0]);
        assert!(lines[0].contains(&format!(" token={token} ")), "{}", lines[0]);
        assert!(lines[0].contains(" has_urgency_hint=false "), "{}", lines[0]);
    }
}

#[test]
fn a_later_page_load_shows_nothing() {
    let started = normal();
    on_first_load(started.app.handle());
    assert_eq!(started.activator.told(), [presented("main", None)]);

    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), Vec::<Told>::new());
}

#[test]
fn the_page_load_plays_no_part_in_a_hidden_start() {
    let started = hidden();

    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), Vec::<Told>::new());
    assert!(started.first().is_hidden_pending());
}

#[test]
fn only_a_hidden_start_asks_the_tray_host_and_only_at_setup() {
    let (shown, hiding) = (normal(), hidden());

    let (asked_by_shown, asked_by_hiding) = (shown.set_up_with_tray(), hiding.set_up_with_tray());
    assert_eq!(hiding.run_out(), Vec::<Duration>::new());
    on_first_load(shown.app.handle());
    on_first_load(hiding.app.handle());

    assert_eq!(asked_by_shown.asked.load(Ordering::SeqCst), 0);
    assert_eq!(asked_by_hiding.asked.load(Ordering::SeqCst), 1);
}

#[test]
fn the_main_window_counts_as_open_for_the_dock_while_its_first_showing_is_due() {
    let (started, hiding) = (normal(), hidden());

    assert!(is_main_open(started.app.handle(), false));
    assert!(!is_main_open(hiding.app.handle(), false));
    assert!(is_main_open(hiding.app.handle(), true));
    first_appear(started.app.handle(), true);
    assert!(!is_main_open(started.app.handle(), false));
}

#[test]
fn only_a_hidden_start_hides_the_dock_icon_at_setup() {
    let (started, hiding) = (normal(), hidden());

    started.set_up_with_tray();
    hiding.set_up_with_tray();

    assert!(started.dock_is_shown());
    assert!(!hiding.dock_is_shown());
}
