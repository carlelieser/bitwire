//! What a window receives when an engine call fails.

use bitwire_desktop::call_failure::CallFailure;
use bw_core::api::RpcError;
use bw_rpc_client::ClientError;
use serde_json::json;

#[test]
fn an_engine_refusal_reaches_the_window_as_sent() {
    let sent = json!({
        "code": 1104,
        "message": "invalid input: retry.base is longer than retry.cap",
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
