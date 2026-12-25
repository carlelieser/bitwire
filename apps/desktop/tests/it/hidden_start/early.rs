//! Requests that come before the first showing: a second start or the tray
//! shows the window at once and the first showing then does nothing; a
//! link or file waits for it and opens as the main window's sheet, and one
//! opened during a hidden start makes the window show.

use std::time::Duration;

use bitwire_desktop::activation::Trigger;
use bitwire_desktop::add::{self, Destination, Pending};
use bitwire_desktop::{Dock, PAGE_PATIENCE, before_first_appearance, first_appear, on_second_start};
use tauri::Manager;

use super::{Started, hidden, normal};
use crate::activation::fakes::{LINK, START, arguments};

/// A second start, then the page's first load: one raise in all.
fn raises_with_a_second_start_first(started: &Started) -> usize {
    on_second_start(started.app.handle(), arguments(&[START]));
    first_appear(started.app.handle(), true);
    started.raises()
}

#[test]
fn a_second_start_before_the_page_loads_shows_the_window_once() {
    assert_eq!(raises_with_a_second_start_first(&normal()), 1);
}

#[test]
fn the_tray_before_the_page_loads_shows_the_window_once() {
    let started = normal();
    let shown = bitwire_desktop::tray::choose(started.app.handle(), "show");
    tauri::async_runtime::block_on(shown).expect("shown");

    first_appear(started.app.handle(), true);

    assert_eq!(started.raises(), 1);
}

#[test]
fn a_hidden_start_shown_by_a_later_start_stays_shown() {
    let started = hidden();
    before_first_appearance(started.app.handle());

    assert_eq!(raises_with_a_second_start_first(&started), 1);
    assert!(started.app.state::<Dock>().is_shown());
}

/// What waits for the main window's add dialog and for one of its own.
fn waiting(started: &Started) -> (String, String) {
    let pending = started.app.state::<Pending>();
    (
        pending.take(Destination::Sheet),
        pending.take(Destination::Standalone),
    )
}

#[test]
fn a_link_opened_before_the_first_showing_waits_and_opens_as_the_main_windows_sheet() {
    let started = normal();

    add::open(started.app.handle(), LINK, Trigger::Dock).expect("opened");
    let before = started.raises();
    first_appear(started.app.handle(), true);

    assert_eq!(before, 0);
    assert_eq!(started.raises(), 1);
    assert_eq!(waiting(&started), (LINK.to_owned(), String::new()));
    assert!(started.app.get_webview_window(add::window::LABEL).is_none());
}

#[test]
fn a_link_opened_during_a_hidden_start_makes_the_window_first_show() {
    let started = hidden();
    before_first_appearance(started.app.handle());

    add::open(started.app.handle(), LINK, Trigger::Dock).expect("opened");
    first_appear(started.app.handle(), true);

    assert_eq!(started.raises(), 1);
    assert_eq!(waiting(&started), (LINK.to_owned(), String::new()));
    assert!(started.app.get_webview_window(add::window::LABEL).is_none());
}

#[test]
fn a_link_opened_during_a_hidden_start_shows_the_window_by_10_s_without_a_page_load() {
    let started = hidden();
    before_first_appearance(started.app.handle());
    add::open(started.app.handle(), LINK, Trigger::Dock).expect("opened");
    let (first, mut waits) = (started.first(), Vec::<Duration>::new());

    tauri::async_runtime::block_on(started.clock.run(first.settled(), |wake| waits.push(wake)));

    assert_eq!(waits, [PAGE_PATIENCE]);
    assert_eq!(started.raises(), 1);
}
