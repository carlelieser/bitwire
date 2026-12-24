//! The argument that starts the QA WebDriver server (ADR-0014).

use std::ffi::OsString;

use bitwire_desktop::qa_webdriver::{PortArgumentError, requested_port, with_server};
use tauri::test::{mock_builder, mock_context, noop_assets};

/// The name the plugin registers under.
const PLUGIN: &str = "wdio-webdriver";

fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn not_a_port(value: Option<&str>) -> PortArgumentError {
    PortArgumentError::NotAPort {
        value: value.map(str::to_owned),
    }
}

#[test]
fn the_port_after_the_argument_is_the_one_asked_for() {
    let given = args(&["bitwire-desktop", "--qa-webdriver-port", "4445"]);

    assert_eq!(requested_port(given), Ok(Some(4445)));
}

#[test]
fn the_port_joined_by_an_equals_sign_is_the_one_asked_for() {
    let given = args(&["bitwire-desktop", "--qa-webdriver-port=4445"]);

    assert_eq!(requested_port(given), Ok(Some(4445)));
}

#[test]
fn without_the_argument_no_server_is_asked_for() {
    let given = args(&["bitwire-desktop", "4445"]);

    assert_eq!(requested_port(given), Ok(None));
}

#[test]
fn a_value_that_is_not_a_port_is_refused() {
    for value in ["0", "65536", "port", "-1"] {
        let given = args(&["bitwire-desktop", "--qa-webdriver-port", value]);

        assert_eq!(requested_port(given), Err(not_a_port(Some(value))), "{value}");
    }
}

#[test]
fn an_empty_value_after_the_equals_sign_is_refused() {
    let given = args(&["bitwire-desktop", "--qa-webdriver-port="]);

    assert_eq!(requested_port(given), Err(not_a_port(Some(""))));
}

#[test]
fn the_argument_without_a_port_is_refused() {
    let given = args(&["bitwire-desktop", "--qa-webdriver-port"]);

    assert_eq!(requested_port(given), Err(not_a_port(None)));
}

#[test]
fn a_repeated_argument_is_refused() {
    let given = args(&[
        "bitwire-desktop",
        "--qa-webdriver-port",
        "4445",
        "--qa-webdriver-port=4446",
    ]);

    let values = vec![Some("4445".to_owned()), Some("4446".to_owned())];
    assert_eq!(requested_port(given), Err(PortArgumentError::Repeated { values }));
}

#[test]
fn without_a_port_the_plugin_is_not_registered() {
    let builder = with_server(mock_builder(), args(&["bitwire-desktop"])).expect("no server asked for");

    let app = builder.build(mock_context(noop_assets())).expect("app");

    assert!(
        !app.handle().remove_plugin(PLUGIN),
        "the WebDriver plugin was registered"
    );
}
