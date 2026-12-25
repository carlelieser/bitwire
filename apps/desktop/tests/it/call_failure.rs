//! What a window receives when an engine call fails.

use bitwire_desktop::call_failure::{CallFailure, Rejection};
use bw_core::api::{ErrorKind, RpcError};
use bw_rpc_client::ClientError;
use serde_json::json;

#[test]
fn an_engine_refusal_reaches_the_window_as_sent() {
    let sent = json!({
        "code": 1104,
        "message": "retry.base is longer than retry.cap",
        "data": { "kind": "invalid_input", "future": { "added": true } },
    });
    let error: RpcError = serde_json::from_value(sent.clone()).expect("an RPC error");

    let failure = CallFailure::from(ClientError::Rpc(error));

    let window = serde_json::to_value(&failure).expect("JSON");
    assert_eq!(window, json!({ "kind": "engine", "error": sent }));
}

#[test]
fn a_lost_connection_and_a_bad_reply_are_told_apart() {
    let closed = CallFailure::from(ClientError::Io(std::io::Error::other("broken pipe")));
    let garbled = CallFailure::from(ClientError::Protocol("expected a reply".to_owned()));

    assert_eq!(
        serde_json::to_value(&closed).expect("JSON"),
        json!({ "kind": "closed", "cause": "broken pipe" })
    );
    assert_eq!(
        serde_json::to_value(&garbled).expect("JSON"),
        json!({ "kind": "badReply", "cause": "expected a reply" })
    );
    assert_eq!(
        serde_json::to_value(CallFailure::NotConnected).expect("JSON"),
        json!({ "kind": "notConnected" })
    );
}

#[test]
fn a_window_is_told_the_generation_a_failed_call_was_sent_on_beside_the_failure() {
    let closed = Rejection {
        failure: CallFailure::Closed {
            cause: "broken pipe".to_owned(),
            sent: true,
        },
        generation: 3,
    };
    let not_connected = Rejection {
        failure: CallFailure::NotConnected,
        generation: 0,
    };

    assert_eq!(
        serde_json::to_value(&closed).expect("JSON"),
        json!({ "kind": "closed", "cause": "broken pipe", "generation": 3, "outcome": "unknown" })
    );
    assert_eq!(
        serde_json::to_value(&not_connected).expect("JSON"),
        json!({ "kind": "notConnected", "generation": 0 })
    );
}

/// P-122: the engine may have done a call whose connection closed, so the
/// window says it can't tell; a refusal, or a call never sent, is known.
#[test]
fn a_window_is_told_the_outcome_is_unknown_only_of_a_sent_call_whose_connection_closed() {
    let outcome = |failure: CallFailure| {
        let rejection = Rejection {
            failure,
            generation: 1,
        };
        serde_json::to_value(&rejection).expect("JSON")["outcome"].clone()
    };
    let refused = RpcError {
        code: ErrorKind::NotFound.code(),
        message: "No job has that id.".to_owned(),
        data: serde_json::Value::Null,
    };

    let reset = || std::io::Error::other("reset");

    assert_eq!(
        outcome(CallFailure::from(ClientError::Io(reset()))),
        json!("unknown")
    );
    assert_eq!(
        outcome(CallFailure::from(ClientError::NotSent(reset()))),
        serde_json::Value::Null
    );
    assert_eq!(
        outcome(CallFailure::Engine { error: refused }),
        serde_json::Value::Null
    );
    assert_eq!(outcome(CallFailure::NotConnected), serde_json::Value::Null);
    assert_eq!(
        outcome(CallFailure::TooLarge { bytes: 2, limit: 1 }),
        serde_json::Value::Null
    );
}

/// The window words these the same way: apps/ui/src/engine/errors.test.ts.
#[test]
fn the_shell_words_each_failure_as_the_window_does() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../fixtures/call_failures.json")).expect("fixture");

    for case in cases {
        let failure: CallFailure = serde_json::from_value(case["failure"].clone()).expect("a failure");
        assert_eq!(serde_json::to_value(&failure).expect("JSON"), case["failure"]);
        assert_eq!(failure.to_string(), case["text"].as_str().expect("text"));
    }
}

/// The window words these the same way: apps/ui/src/engine/locked.test.ts.
#[test]
fn a_refused_change_of_a_locked_setting_is_worded_from_its_layer_not_the_engines_message() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../fixtures/locked_failures.json")).expect("fixture");

    for case in cases {
        let failure: CallFailure = serde_json::from_value(case["failure"].clone()).expect("a failure");
        assert_eq!(failure.to_string(), case["text"].as_str().expect("text"));
    }
}

#[test]
fn only_the_engine_having_nothing_under_the_id_counts_as_not_found() {
    let refusal = |kind| CallFailure::from(ClientError::Rpc(RpcError::new(kind, "no job 01J")));

    assert!(refusal(ErrorKind::NotFound).is_not_found());
    assert!(!refusal(ErrorKind::InvalidState).is_not_found());
    assert!(!CallFailure::NotConnected.is_not_found());
}
