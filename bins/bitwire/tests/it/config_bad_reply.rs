//! `bitwire config` against an engine whose settings reply is not
//! settings: a value not of its key's kind, or no sources. A key the
//! reply leaves out is one the engine's build lacks; a key it holds must
//! be of its kind (ARCHITECTURE §15, Updates).

use serde_json::{Value, json};

use crate::support::settings_fake::{answering, run_against, this_build_settings};

/// This build's settings with `key` set to `value`.
async fn settings_with(key: &str, value: Value) -> Value {
    let mut view = this_build_settings().await;
    view[key] = value;
    view
}

const NOT_A_NUMBER: &str = "error: bad reply from engine: connections.per_job is not a whole number\n";
const NO_SOURCES: &str = "error: bad reply from engine: the settings have no sources\n";

async fn wrong_kind(args: &[&str]) -> (u8, String) {
    let settings = settings_with("connections.per_job", json!("eight")).await;
    let ran = run_against(answering(settings), args).await;
    (ran.code, ran.err)
}

async fn empty(args: &[&str]) -> (u8, String) {
    let ran = run_against(answering(json!({})), args).await;
    (ran.code, ran.err)
}

#[tokio::test]
async fn show_of_a_value_not_of_its_kind_is_a_bad_reply() {
    assert_eq!(
        wrong_kind(&["config", "show"]).await,
        (1, NOT_A_NUMBER.to_owned())
    );
}

#[tokio::test]
async fn get_of_a_value_not_of_its_kind_is_a_bad_reply() {
    let got = wrong_kind(&["config", "get", "retry.cap"]).await;

    assert_eq!(got, (1, NOT_A_NUMBER.to_owned()));
}

#[tokio::test]
async fn reset_answered_with_a_value_not_of_its_kind_is_a_bad_reply() {
    let got = wrong_kind(&["config", "reset", "retry.cap"]).await;

    assert_eq!(got, (1, NOT_A_NUMBER.to_owned()));
}

#[tokio::test]
async fn show_of_no_settings_is_a_bad_reply() {
    assert_eq!(empty(&["config", "show"]).await, (1, NO_SOURCES.to_owned()));
}

#[tokio::test]
async fn get_of_no_settings_is_a_bad_reply() {
    assert_eq!(
        empty(&["config", "get", "retry.cap"]).await,
        (1, NO_SOURCES.to_owned())
    );
}

#[tokio::test]
async fn reset_answered_with_no_settings_is_a_bad_reply() {
    assert_eq!(empty(&["config", "reset"]).await, (1, NO_SOURCES.to_owned()));
}

#[tokio::test]
async fn sources_that_are_not_an_object_are_a_bad_reply() {
    let settings = settings_with("sources", json!([])).await;

    let ran = run_against(answering(settings), &["config", "show"]).await;

    let expected = "error: bad reply from engine: the settings' sources are not an object\n";
    assert_eq!((ran.code, ran.err.as_str()), (1, expected));
}

#[tokio::test]
async fn a_crash_report_switch_that_is_not_true_or_false_is_a_bad_reply() {
    let settings = settings_with("telemetry.crash_reports", json!("yes")).await;

    let ran = run_against(answering(settings), &["config", "get", "retry.cap"]).await;

    let expected = "error: bad reply from engine: telemetry.crash_reports is not true or false\n";
    assert_eq!((ran.code, ran.err.as_str()), (1, expected));
}
