//! A start with or without `--hidden` (ARCHITECTURE §10.1), on Tauri's mock
//! runtime with a fake activator: a normal start shows the main window once
//! its page has loaded, a hidden start leaves it hidden where a tray icon can
//! bring it back and shows it where none can, the first raise carries the
//! start's activation token, a later page load shows nothing, and a hidden
//! second start neither raises the window nor passes `--hidden` on.

use std::sync::Arc;

use bitwire_desktop::activation::second_start;
use bitwire_desktop::launch::{Appearance, HIDDEN, first_appearance, is_hidden_start};
use bitwire_desktop::{FirstAppearance, first_appear, on_second_start};
use tauri::Manager;

use crate::support::activator::{FakeActivator, Told, app, presented};

const START: &str = "/usr/bin/bitwire-desktop";
const LINK: &str = "https://a.example/one.iso";

/// What the main window was told after its page first loaded, for a start
/// that is hidden or not, with the start's token, on a desktop with a tray
/// or without.
fn told_on_first_load(is_hidden: bool, token: Option<&str>, has_tray: bool) -> Vec<Told> {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    app.manage(FirstAppearance::new(is_hidden, token.map(str::to_owned)));
    first_appear(app.handle(), has_tray);
    activator.told().into_iter().take(1).collect()
}

#[test]
fn a_normal_start_shows_the_main_window() {
    assert_eq!(told_on_first_load(false, None, true), [presented("main", None)]);
    assert_eq!(told_on_first_load(false, None, false), [presented("main", None)]);
}

#[test]
fn a_hidden_start_with_a_tray_leaves_the_main_window_hidden() {
    assert_eq!(told_on_first_load(true, None, true), Vec::<Told>::new());
}

#[test]
fn a_hidden_start_with_no_tray_shows_the_main_window() {
    assert_eq!(told_on_first_load(true, None, false), [presented("main", None)]);
}

#[test]
fn the_first_raise_carries_the_starts_activation_token() {
    assert_eq!(
        told_on_first_load(false, Some("launcher-token"), true),
        [presented("main", Some("launcher-token"))]
    );
}

#[test]
fn the_first_raise_writes_its_line_as_the_start() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    app.manage(FirstAppearance::new(false, None));
    first_appear(app.handle(), true);

    let lines = activator.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(" trigger=start "), "{}", lines[0]);
}

#[test]
fn a_later_page_load_shows_nothing() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    app.manage(FirstAppearance::new(false, None));
    first_appear(app.handle(), true);
    drop(activator.told());

    first_appear(app.handle(), true);

    assert_eq!(activator.told(), Vec::<Told>::new());
}

fn arguments(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|&argument| argument.to_owned()).collect()
}

#[test]
fn a_start_is_hidden_when_its_arguments_ask_for_it() {
    assert!(is_hidden_start(&arguments(&[START, HIDDEN])));
    assert!(!is_hidden_start(&arguments(&[START])));
    assert!(!is_hidden_start(&arguments(&[HIDDEN])));
    assert!(!is_hidden_start(&arguments(&[
        START,
        "--hidden=false",
        "--hiddenx"
    ])));
}

#[test]
fn the_window_stays_hidden_only_when_asked_and_a_tray_can_bring_it_back() {
    assert_eq!(first_appearance(false, true), Appearance::Shown);
    assert_eq!(first_appearance(false, false), Appearance::Shown);
    assert_eq!(first_appearance(true, true), Appearance::Hidden);
    assert_eq!(first_appearance(true, false), Appearance::Shown);
}

#[test]
fn hidden_is_taken_out_of_a_second_starts_arguments_never_passed_on_as_a_link() {
    let start = second_start(arguments(&[START, HIDDEN, LINK]));

    assert!(start.is_hidden);
    assert_eq!(start.argv, arguments(&[START, LINK]));
    assert!(!second_start(arguments(&[START, LINK])).is_hidden);
}

#[test]
fn a_hidden_second_start_leaves_the_main_window_as_it_is() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    on_second_start(app.handle(), arguments(&[START, HIDDEN]));

    assert_eq!(activator.told(), Vec::<Told>::new());
}
