//! A start's activation token: what it takes from the environment, and
//! what the running instance takes from the arguments a second start hands
//! over. A token is opaque: 1 to 1,024 bytes of UTF-8 with no control
//! character (A-114).

use std::collections::HashMap;
use std::sync::Arc;

use bitwire_desktop::activation::{Activation, Given, Taken, Trigger, second_start, taken, with_token};
use bitwire_desktop::on_second_start;

use super::fakes::{FakeActivator, LINK, START, app, arguments, presented, token_argument};

/// An environment holding these variables, looked up as bytes.
fn environment(variables: &[(&str, &[u8])]) -> impl Fn(&str) -> Option<Vec<u8>> + use<> {
    let variables: HashMap<String, Vec<u8>> = variables
        .iter()
        .map(|&(name, value)| (name.to_owned(), value.to_vec()))
        .collect();
    move |name| variables.get(name).cloned()
}

fn token(text: &str) -> Given {
    Given::Token(text.to_owned())
}

#[test]
fn a_second_starts_activation_token_reaches_the_main_window() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let given = taken(environment(&[("XDG_ACTIVATION_TOKEN", b"launcher-token")])).given;

    on_second_start(app.handle(), with_token(arguments(&[START]), given.token()));

    assert_eq!(activator.told(), [presented("main", Some("launcher-token"))]);
}

/// GNOME's token for a second start once it has matched the running window
/// to a launcher entry named "Bitwire QU": 48 bytes, one of them a space
/// (QA-APP-17).
const MATCHED_TOKEN: &str = "gnome-shell/Bitwire QU/2817-0-qa-guest_TIME12345";
/// The same from an entry whose name has a letter outside ASCII.
const ACCENTED_TOKEN: &str = "gnome-shell/Bitwire Qé/2817-0-qa-guest_TIME1234";
/// Its form before GNOME has matched the window, as for a running instance
/// started from a shell: 36 bytes, all printable ASCII (QA-APP-18).
const UNMATCHED_TOKEN: &str = "6f1c2d3e-4b5a-4c6d-8e7f-90a1b2c3d4e5";

/// The path QA-APP-17 failed on: the second start's own environment check,
/// then the hand-over's argument, then the running instance's.
#[test]
fn a_launcher_token_that_holds_the_entrys_name_reaches_the_main_window() {
    for token in [MATCHED_TOKEN, ACCENTED_TOKEN, UNMATCHED_TOKEN] {
        let activator = Arc::new(FakeActivator::default());
        let app = app(&activator);
        let given = taken(environment(&[("XDG_ACTIVATION_TOKEN", token.as_bytes())])).given;

        on_second_start(app.handle(), with_token(arguments(&[START]), given.token()));

        assert_eq!(activator.told(), [presented("main", Some(token))], "{token}");
    }
}

#[test]
fn a_token_that_starts_like_a_flag_is_taken_whole() {
    let start = second_start(vec![START.to_owned(), token_argument("--looks-like-a-flag")]);

    let token = Some("--looks-like-a-flag".to_owned());
    assert_eq!(start.activation, Activation::new(Trigger::SecondInstance, token));
    assert_eq!(start.argv, arguments(&[START]));
}

#[test]
fn the_token_the_hand_over_appends_beats_one_typed_before_it() {
    let typed = arguments(&[START, "--activation-token=typed"]);

    let start = second_start(with_token(typed, Some("launcher-token")));

    let token = Some("launcher-token".to_owned());
    assert_eq!(start.activation, Activation::new(Trigger::SecondInstance, token));
}

#[test]
fn the_token_argument_is_taken_out_before_anything_reads_the_arguments() {
    let start = second_start(arguments(&[START, "--activation-token=secret-token", LINK]));

    assert_eq!(start.argv, arguments(&[START, LINK]));
    let token = Some("secret-token".to_owned());
    assert_eq!(start.activation, Activation::new(Trigger::SecondInstance, token));
    assert!(!format!("{start:?}").contains("secret-token"));
}

#[test]
fn every_other_argument_reaches_the_running_instance_unchanged_and_in_order() {
    let given = arguments(&[START, LINK, "https://a.example/two.iso", "two words"]);

    let handed_over = second_start(with_token(given.clone(), Some("launcher-token")));
    let through_the_plugin = second_start(given.clone());

    assert_eq!(handed_over.argv, given);
    assert_eq!(through_the_plugin.argv, given);
    assert_eq!(
        through_the_plugin.activation,
        Activation::by(Trigger::SecondInstance)
    );
}

#[test]
fn a_token_is_1_to_1024_bytes_of_utf_8_with_no_control_character() {
    let given_of = |text: &str| second_start(vec![START.to_owned(), token_argument(text)]).activation;
    let given = |given: Given| Activation::given(Trigger::SecondInstance, given);
    let longest = "t".repeat(1024);

    assert_eq!(given_of(&longest), given(token(&longest)));
    assert_eq!(given_of("gnome token"), given(token("gnome token")));
    assert_eq!(given_of("gnöme"), given(token("gnöme")));
    assert_eq!(given_of(&"t".repeat(1025)), given(Given::Rejected));
    assert_eq!(given_of("gnome\u{7}token"), given(Given::Rejected));
    assert_eq!(given_of("gnome\u{85}token"), given(Given::Rejected));
    assert_eq!(given_of(""), given(Given::None));
}

/// The limit counts bytes, not characters: "é" is two.
#[test]
fn the_token_limit_counts_bytes_not_characters() {
    let given_of = |text: &str| second_start(vec![START.to_owned(), token_argument(text)]).activation;
    let given = |given: Given| Activation::given(Trigger::SecondInstance, given);
    let bytes_1024 = "t".repeat(1022) + "é";
    let bytes_1025 = "t".repeat(1023) + "é";

    assert_eq!(given_of(&bytes_1024), given(token(&bytes_1024)));
    assert_eq!(bytes_1025.chars().count(), 1024);
    assert_eq!(given_of(&bytes_1025), given(Given::Rejected));
}

#[test]
fn a_start_takes_wayland_s_token_first_and_removes_every_variable_that_is_set() {
    let both = environment(&[
        ("XDG_ACTIVATION_TOKEN", b"wayland-token"),
        ("DESKTOP_STARTUP_ID", b"x11-id_TIME1234"),
        ("PATH", b"/usr/bin"),
    ]);
    let one = environment(&[("DESKTOP_STARTUP_ID", b"x11-id_TIME1234")]);

    assert_eq!(
        taken(both),
        Taken {
            given: token("wayland-token"),
            to_remove: vec!["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"],
        }
    );
    assert_eq!(
        taken(one),
        Taken {
            given: token("x11-id_TIME1234"),
            to_remove: vec!["DESKTOP_STARTUP_ID"],
        }
    );
    assert_eq!(
        taken(environment(&[])),
        Taken {
            given: Given::None,
            to_remove: vec![],
        }
    );
}

#[test]
fn x11s_startup_id_stands_in_for_an_empty_or_refused_wayland_token() {
    let empty = environment(&[
        ("XDG_ACTIVATION_TOKEN", b""),
        ("DESKTOP_STARTUP_ID", b"x11-id_TIME1234"),
    ]);
    let refused = environment(&[
        ("XDG_ACTIVATION_TOKEN", b"tab\tbetween"),
        ("DESKTOP_STARTUP_ID", b"x11-id_TIME1234"),
    ]);

    assert_eq!(taken(empty).given, token("x11-id_TIME1234"));
    assert_eq!(taken(refused).given, token("x11-id_TIME1234"));
}

#[test]
fn an_empty_variable_is_none_given_and_is_still_removed() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);

    let taken = taken(environment(&[("XDG_ACTIVATION_TOKEN", b"")]));
    on_second_start(app.handle(), with_token(arguments(&[START]), taken.given.token()));

    assert_eq!(taken.given, Given::None);
    assert_eq!(taken.to_remove, ["XDG_ACTIVATION_TOKEN"]);
    assert!(activator.lines()[0].contains(" token=false "));
}

#[test]
fn a_variable_that_is_not_utf_8_or_holds_a_control_character_is_refused() {
    let not_utf_8 = environment(&[("XDG_ACTIVATION_TOKEN", b"gnome\xfftoken")]);
    let delete = environment(&[("DESKTOP_STARTUP_ID", b"x11\x7fid")]);

    assert_eq!(taken(not_utf_8).given, Given::Rejected);
    assert_eq!(taken(delete).given, Given::Rejected);
}
