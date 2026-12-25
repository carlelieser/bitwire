//! The first showing once the page has loaded: whether it shows, with what
//! token, what it writes, and that it asks for no attention.

use std::time::Duration;

use bitwire_desktop::activation::{Activator, Given};
use bitwire_desktop::{Dock, before_first_appearance, first_appear, is_main_open, on_first_load};
use tauri::Manager;
use tauri::test::MockRuntime;

use super::{Started, hidden, normal, start};
use crate::activation::fakes::{Told, presented};

/// What the main window was told after its page first loaded, on a desktop
/// with a tray or without.
fn told_on_first_load(started: &Started, has_tray: bool) -> Vec<Told> {
    first_appear(started.app.handle(), has_tray);
    started.activator.told()
}

#[test]
fn a_normal_start_shows_the_main_window_and_asks_for_no_attention() {
    assert_eq!(told_on_first_load(&normal(), true), [presented("main", None)]);
    assert_eq!(told_on_first_load(&normal(), false), [presented("main", None)]);
}

#[test]
fn a_hidden_start_with_a_tray_leaves_the_main_window_hidden() {
    assert_eq!(told_on_first_load(&hidden(), true), Vec::<Told>::new());
}

#[test]
fn a_hidden_start_with_no_tray_shows_the_main_window() {
    assert_eq!(told_on_first_load(&hidden(), false), [presented("main", None)]);
}

#[test]
fn the_first_showing_carries_the_starts_token_and_checks_no_focus_later() {
    let started = start(false, Given::Token("launcher-token".to_owned()));
    let told = told_on_first_load(&started, true);
    let mut waits: Vec<Duration> = Vec::new();

    let activations = started.app.state::<Activator<MockRuntime>>();
    let settled = started.clock.run(activations.settled(), |wake| waits.push(wake));
    tauri::async_runtime::block_on(settled);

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
    first_appear(started.app.handle(), true);
    drop(started.activator.told());

    first_appear(started.app.handle(), true);

    assert_eq!(started.activator.told(), Vec::<Told>::new());
}

#[test]
fn only_a_hidden_start_asks_whether_there_is_a_tray() {
    let asked = |started: &Started, has_tray: bool| {
        let mut is_asked = false;
        let check = || {
            is_asked = true;
            async move { has_tray }
        };
        tauri::async_runtime::block_on(on_first_load(started.app.handle().clone(), check));
        (is_asked, started.raises())
    };

    assert_eq!(asked(&normal(), false), (false, 1));
    assert_eq!(asked(&hidden(), false), (true, 1));
    assert_eq!(asked(&hidden(), true), (true, 0));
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

    before_first_appearance(started.app.handle());
    before_first_appearance(hiding.app.handle());

    assert!(started.app.state::<Dock>().is_shown());
    assert!(!hiding.app.state::<Dock>().is_shown());
}
