//! The argument that starts the QA WebDriver server (ADR-0014).

use std::ffi::OsString;

use bitwire_desktop::qa_webdriver::{PortArgumentError, requested_port};

fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

#[test]
fn the_port_after_the_argument_is_the_one_asked_for() {
    let given = args(&["bitwire-desktop", "--qa-webdriver-port", "4445"]);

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

        let error = PortArgumentError {
            value: Some(value.to_owned()),
        };
        assert_eq!(requested_port(given), Err(error), "{value}");
    }
}

#[test]
fn the_argument_without_a_port_is_refused() {
    let given = args(&["bitwire-desktop", "--qa-webdriver-port"]);

    assert_eq!(requested_port(given), Err(PortArgumentError { value: None }));
}
