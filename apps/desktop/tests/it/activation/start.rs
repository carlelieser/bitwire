//! A start's activation token: from the environment, through the
//! arguments a second start hands over, and out of the environment.

use std::collections::HashMap;
use std::sync::Arc;

use bitwire_desktop::activation::{
    Activation, Environment, Trigger, VARIABLES, from_environment, second_start, take_token, with_token,
};
use bitwire_desktop::on_second_start;

use super::fakes::{FakeActivator, LINK, START, app, arguments, presented, token_argument};

#[test]
fn a_second_starts_activation_token_reaches_the_main_window() {
    let activator = Arc::new(FakeActivator::default());
    let app = app(&activator);
    let token =
        from_environment(|name| (name == "XDG_ACTIVATION_TOKEN").then(|| "launcher-token".to_owned()));

    on_second_start(app.handle(), with_token(arguments(&[START]), token.as_deref()));

    assert_eq!(activator.told(), [presented("main", Some("launcher-token"))]);
}

#[test]
fn x11s_startup_id_stands_in_when_there_is_no_wayland_token() {
    let read = |name: &str| match name {
        "XDG_ACTIVATION_TOKEN" => Some(String::new()),
        "DESKTOP_STARTUP_ID" => Some("shell-42_TIME1234".to_owned()),
        _ => None,
    };

    assert_eq!(from_environment(read), Some("shell-42_TIME1234".to_owned()));
    assert_eq!(from_environment(|_| None), None);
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
fn a_token_is_one_to_1024_printable_ascii_characters_and_anything_else_is_none() {
    let token_of = |token: &str| second_start(vec![START.to_owned(), token_argument(token)]).activation;
    let none = Activation::by(Trigger::SecondInstance);
    let longest = "t".repeat(1024);

    assert_eq!(
        token_of(&longest),
        Activation::new(Trigger::SecondInstance, Some(longest.clone()))
    );
    assert_eq!(token_of(&"t".repeat(1025)), none);
    assert_eq!(token_of(""), none);
    assert_eq!(token_of("gnome\u{7}token"), none);
    assert_eq!(token_of("gnome token"), none);
    assert_eq!(token_of("gnöme"), none);
    assert_eq!(from_environment(|_| Some("t".repeat(1025))), None);
}

/// A map standing in for the process environment.
struct FakeEnvironment(HashMap<String, String>);

impl Environment for FakeEnvironment {
    fn var(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned()
    }

    fn remove(&mut self, name: &str) {
        self.0.remove(name);
    }
}

#[test]
fn the_token_is_taken_out_of_the_environment_the_engine_inherits() {
    let mut environment = FakeEnvironment(HashMap::from([
        ("XDG_ACTIVATION_TOKEN".to_owned(), "gnome-token".to_owned()),
        ("DESKTOP_STARTUP_ID".to_owned(), "gnome-token".to_owned()),
        ("PATH".to_owned(), "/usr/bin".to_owned()),
    ]));

    let token = take_token(&mut environment);

    assert_eq!(token, Some("gnome-token".to_owned()));
    let left: Vec<&str> = environment.0.keys().map(String::as_str).collect();
    assert_eq!(left, ["PATH"]);
    assert!(VARIABLES.iter().all(|name| environment.var(name).is_none()));
}
