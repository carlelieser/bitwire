use bitwire_desktop::notify::content::Response;
use bitwire_desktop::notify::notifier::MAX_WAITING;
use bitwire_desktop::notify::shown::{DEFAULT_ACTION, Shown, response_of};

#[test]
fn the_notification_itself_and_each_button_answer_as_themselves() {
    assert_eq!(response_of(DEFAULT_ACTION), Response::Default);
    assert_eq!(response_of("open"), Response::Action("open".to_owned()));
}

#[test]
fn an_answer_finds_bitwires_id_and_the_close_after_it_forgets_it() {
    let mut shown = Shown::default();
    shown.put(7, "bitwire-1".to_owned());

    let action = shown.bitwire_id(7, &Response::Action("open".to_owned()));
    let closed = shown.bitwire_id(7, &Response::Closed);
    let after = shown.bitwire_id(7, &Response::Default);

    assert_eq!(
        (action.as_deref(), closed.as_deref(), after),
        (Some("bitwire-1"), Some("bitwire-1"), None)
    );
}

#[test]
fn only_as_many_as_the_notifier_remembers_are_kept() {
    let mut shown = Shown::default();
    for server_id in 0..=u32::try_from(MAX_WAITING).expect("fits") {
        shown.put(server_id, format!("bitwire-{server_id}"));
    }

    assert_eq!(shown.bitwire_id(0, &Response::Default), None);
    assert_eq!(
        shown.bitwire_id(1, &Response::Default).as_deref(),
        Some("bitwire-1")
    );
}
