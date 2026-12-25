//! What a start's arguments and page loads decide: whether it is hidden,
//! with which token, and which load first shows the window.

use bitwire_desktop::activation::{Given, second_start};
use bitwire_desktop::launch::{
    Appearance, HIDDEN, first_appearance, is_hidden_start, is_window_open, take_hidden,
};
use bitwire_desktop::{first_appear, is_first_showing_signal, on_second_start};
use tauri::webview::PageLoadEvent;

use super::{hidden, normal, start};
use crate::activation::fakes::{LINK, START, arguments, asked_anew, presented};

#[test]
fn a_start_is_hidden_when_its_arguments_ask_for_it_before_any_double_dash() {
    assert!(is_hidden_start(&arguments(&[START, HIDDEN])));
    assert!(is_hidden_start(&arguments(&[START, LINK, HIDDEN, "--"])));
    assert!(!is_hidden_start(&arguments(&[START])));
    assert!(!is_hidden_start(&arguments(&[HIDDEN])));
    assert!(!is_hidden_start(&arguments(&[START, "--", HIDDEN])));
    assert!(!is_hidden_start(&arguments(&[START, "--hidden=1", "--hiddenx"])));
}

#[test]
fn hidden_is_taken_out_and_every_other_argument_kept_in_order() {
    assert_eq!(
        take_hidden(arguments(&[START, HIDDEN, LINK, "--", HIDDEN])),
        (true, arguments(&[START, LINK, "--", HIDDEN]))
    );
    assert_eq!(
        take_hidden(arguments(&[HIDDEN, LINK])),
        (false, arguments(&[HIDDEN, LINK]))
    );
}

#[test]
fn each_hidden_before_a_double_dash_is_taken_out() {
    assert_eq!(
        take_hidden(arguments(&[START, HIDDEN, LINK, HIDDEN])),
        (true, arguments(&[START, LINK]))
    );
}

#[test]
fn a_start_takes_its_hidden_flag_from_its_arguments_and_keeps_its_token() {
    assert!(normal().first().is_window_due());
    assert!(hidden().first().is_hidden_pending());
    assert!(!hidden().first().is_window_due());

    let started = start(false, Given::Token("launcher-token".to_owned()));
    first_appear(started.app.handle(), true);
    assert_eq!(
        started.activator.told(),
        [presented("main", Some("launcher-token"))]
    );
}

#[test]
fn the_window_stays_hidden_only_when_asked_and_a_tray_can_bring_it_back() {
    assert_eq!(first_appearance(false, true), Appearance::Shown);
    assert_eq!(first_appearance(false, false), Appearance::Shown);
    assert_eq!(first_appearance(true, true), Appearance::Hidden);
    assert_eq!(first_appearance(true, false), Appearance::Shown);
}

#[test]
fn the_window_is_open_while_shown_or_due_to_show() {
    assert!(is_window_open(true, false));
    assert!(is_window_open(false, true));
    assert!(!is_window_open(false, false));
}

#[test]
fn only_the_main_pages_finished_load_first_shows_the_window() {
    assert!(is_first_showing_signal("main", PageLoadEvent::Finished));
    assert!(!is_first_showing_signal("main", PageLoadEvent::Started));
    assert!(!is_first_showing_signal("settings", PageLoadEvent::Finished));
    assert!(!is_first_showing_signal("add", PageLoadEvent::Finished));
}

#[test]
fn hidden_is_taken_out_of_a_second_starts_arguments_never_passed_on_as_a_link() {
    let start = second_start(arguments(&[START, HIDDEN, LINK]));

    assert_eq!(start.argv, arguments(&[START, LINK]));
}

#[test]
fn a_second_start_takes_only_the_whole_hidden_argument_before_any_double_dash() {
    for argv in [
        arguments(&[START, "--hidden=1"]),
        arguments(&[START, "--hiddenx"]),
        arguments(&[START, "--", HIDDEN]),
    ] {
        assert_eq!(second_start(argv.clone()).argv, argv);
    }
}

#[test]
fn a_second_start_ignores_hidden_and_shows_the_window_as_any_second_start() {
    let started = normal();
    first_appear(started.app.handle(), true);
    drop(started.activator.told());

    on_second_start(started.app.handle(), arguments(&[START, HIDDEN]));

    let [cleared, set] = asked_anew("main");
    assert_eq!(started.activator.told(), [presented("main", None), cleared, set]);
}
