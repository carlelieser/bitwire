//! Requests that come before the first showing: a second start or the tray
//! shows the window at once once it exists, and the first showing then does
//! nothing; one before the window exists asks the first showing for it; a
//! link or file, or the tray's Add… with none, waits for it and opens as
//! the main window's sheet, and one while a hidden start keeps the window
//! hidden makes the window first show, at once once the page has loaded.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitwire_desktop::activation::{Activation, Trigger};
use bitwire_desktop::add::{self, Destination, Offer, Pending};
use bitwire_desktop::{SHOWING_PATIENCE, on_first_load, on_second_start};
use tauri::{Listener, Manager, WebviewUrl, WebviewWindowBuilder};

use super::{Started, block_on, hidden, normal, start_before_its_windows};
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
    let started = start_before_its_windows(false);
    on_second_start(started.app.handle(), arguments(&[START]));
    WebviewWindowBuilder::new(&started.app, "main", WebviewUrl::default())
        .build()
        .expect("main window");

    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), [presented("main", None)]);
}

#[test]
fn a_second_start_before_the_windows_exist_shows_a_hidden_starts_window() {
    let started = start_before_its_windows(true);
    on_second_start(started.app.handle(), arguments(&[START]));
    WebviewWindowBuilder::new(&started.app, "main", WebviewUrl::default())
        .build()
        .expect("main window");
    started.set_up_with_tray();

    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert!(started.dock_is_shown());
    started.run_out();
    assert_eq!(started.activator.told(), Vec::<Told>::new());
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
    started.set_up_without_tray();

    on_second_start(started.app.handle(), arguments(&[START]));
    let waits = started.run_out();

    assert_eq!(waits, Vec::<std::time::Duration>::new());
    assert_eq!(started.activator.told(), raised_without_token());
    assert!(started.dock_is_shown());
}

/// What waits for the main window's add dialog and for one of its own.
fn waiting(started: &Started) -> (String, String) {
    let pending = started.app.state::<Pending>();
    (
        pending.take(Destination::Sheet).text,
        pending.take(Destination::Standalone).text,
    )
}

/// A link dropped on the Dock icon.
fn drop_link(started: &Started) {
    let dock = Activation::by(Trigger::Dock);
    add::open(started.app.handle(), &Offer::by_person(LINK), &dock).expect("opened");
}

#[test]
fn a_link_opened_before_the_first_showing_waits_and_opens_as_the_main_windows_sheet() {
    let started = normal();

    drop_link(&started);
    assert_eq!(started.activator.told(), Vec::<Told>::new());
    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!(waiting(&started), (LINK.to_owned(), String::new()));
    assert!(started.app.get_webview_window(add::window::LABEL).is_none());
}

#[test]
fn a_link_opened_during_a_hidden_start_makes_the_window_first_show() {
    let started = hidden();
    started.set_up_without_tray();

    drop_link(&started);
    on_first_load(started.app.handle());

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!(waiting(&started), (LINK.to_owned(), String::new()));
    assert!(started.app.get_webview_window(add::window::LABEL).is_none());
}

#[test]
fn a_link_opened_during_a_hidden_start_shows_the_window_by_10_s_without_a_page_load() {
    let started = hidden();
    started.set_up_without_tray();
    drop_link(&started);

    let waits = started.run_out();

    assert_eq!(waits, [SHOWING_PATIENCE]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
}

#[test]
fn the_trays_add_during_a_hidden_start_opens_the_dialog_once_the_page_takes_its_text() {
    let started = hidden();
    started.set_up_without_tray();
    let told = Arc::new(AtomicUsize::new(0));
    let heard = Arc::clone(&told);
    started.app.listen_any("add-download", move |_| {
        heard.fetch_add(1, Ordering::SeqCst);
    });

    let tray = Activation::by(Trigger::Tray);
    add::open(started.app.handle(), &Offer::by_person(""), &tray).expect("asked");
    on_first_load(started.app.handle());
    let asked_before_the_page = told.load(Ordering::SeqCst);
    let text = add::window::take_text(started.app.handle(), "main").text;

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!((asked_before_the_page, text.as_str()), (1, ""));
    assert_eq!(told.load(Ordering::SeqCst), 2);
    drop(add::window::take_text(started.app.handle(), "main"));
    assert_eq!(told.load(Ordering::SeqCst), 2);
}

#[test]
fn a_link_after_a_hidden_starts_page_has_loaded_shows_the_window_at_once() {
    let started = hidden();
    started.set_up_without_tray();
    on_first_load(started.app.handle());
    assert_eq!(started.activator.told(), Vec::<Told>::new());

    drop_link(&started);

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!(waiting(&started), (LINK.to_owned(), String::new()));
    assert!(started.app.get_webview_window(add::window::LABEL).is_none());
}

#[test]
fn a_link_once_a_hidden_start_has_settled_in_the_tray_shows_the_main_window_and_its_sheet() {
    let started = hidden();
    started.set_up_with_tray();
    on_first_load(started.app.handle());
    started.run_out();

    drop_link(&started);

    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert_eq!(waiting(&started), (LINK.to_owned(), String::new()));
    assert!(started.app.get_webview_window(add::window::LABEL).is_none());
}
