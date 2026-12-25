//! Requests that come before the first showing: a second start or the tray
//! shows the window at once once it exists, and the first showing then does
//! nothing; a link or file, or the tray's Add… with none, waits for it and
//! opens as the main window's sheet, and one during a hidden start makes
//! the window first show.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitwire_desktop::activation::Trigger;
use bitwire_desktop::add::{self, Destination, Pending};
use bitwire_desktop::{SHOWING_PATIENCE, on_first_load, on_second_start};
use tauri::{Listener, Manager, WebviewUrl, WebviewWindowBuilder};

use super::{NEVER, Started, block_on, hidden, normal, start_before_its_windows};
use crate::activation::fakes::{LINK, START, Told, arguments, asked_anew, presented};

/// A raise with no token from outside the app: shown, then the desktop
/// asked for attention anew.
fn raised_without_token() -> Vec<Told> {
    let [cleared, set] = asked_anew("main");
    vec![presented("main", None), cleared, set]
}

#[test]
fn a_second_start_before_the_page_loads_shows_the_window_once() {
    let started = normal();
    on_second_start(started.app.handle(), arguments(&[START]));
    assert_eq!(started.activator.told(), raised_without_token());

    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), Vec::<Told>::new());
}

#[test]
fn a_second_start_before_the_windows_exist_leaves_the_first_showing_to_show_it() {
    let started = start_before_its_windows();
    on_second_start(started.app.handle(), arguments(&[START]));
    WebviewWindowBuilder::new(&started.app, "main", WebviewUrl::default())
        .build()
        .expect("main window");

    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), [presented("main", None)]);
}

#[test]
fn the_tray_before_the_page_loads_shows_the_window_once() {
    let started = normal();
    let shown = bitwire_desktop::tray::choose(started.app.handle(), "show");
    block_on(shown).expect("shown");
    assert_eq!(started.activator.told(), raised_without_token());

    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), Vec::<Told>::new());
}

#[test]
fn a_hidden_start_shown_by_a_later_start_stays_shown() {
    let started = hidden();
    started.set_up(false, NEVER);

    on_second_start(started.app.handle(), arguments(&[START]));
    let waits = started.run_out();

    assert_eq!(waits, [SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), raised_without_token());
    assert!(started.dock_is_shown());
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
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!(waiting(&started), (LINK.to_owned(), String::new()));
    assert!(started.app.get_webview_window(add::window::LABEL).is_none());
}

#[test]
fn a_link_opened_during_a_hidden_start_makes_the_window_first_show() {
    let started = hidden();
    started.set_up(false, NEVER);

    add::open(started.app.handle(), LINK, Trigger::Dock).expect("opened");
    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!(waiting(&started), (LINK.to_owned(), String::new()));
    assert!(started.app.get_webview_window(add::window::LABEL).is_none());
}

#[test]
fn a_link_opened_during_a_hidden_start_shows_the_window_by_10_s_without_a_page_load() {
    let started = hidden();
    started.set_up(false, NEVER);
    add::open(started.app.handle(), LINK, Trigger::Dock).expect("opened");

    let waits = started.run_out();

    assert_eq!(waits, [SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
}

#[test]
fn the_trays_add_during_a_hidden_start_opens_the_dialog_once_the_page_takes_its_text() {
    let started = hidden();
    started.set_up(false, NEVER);
    let told = Arc::new(AtomicUsize::new(0));
    let heard = Arc::clone(&told);
    started.app.listen_any("add-download", move |_| {
        heard.fetch_add(1, Ordering::SeqCst);
    });

    add::open(started.app.handle(), "", Trigger::Tray).expect("asked");
    on_first_load(started.app.handle());
    let asked_before_the_page = told.load(Ordering::SeqCst);
    let text = add::window::take_text(started.app.handle(), "main");

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!((asked_before_the_page, text.as_str()), (1, ""));
    assert_eq!(told.load(Ordering::SeqCst), 2);
    drop(add::window::take_text(started.app.handle(), "main"));
    assert_eq!(told.load(Ordering::SeqCst), 2);
}
