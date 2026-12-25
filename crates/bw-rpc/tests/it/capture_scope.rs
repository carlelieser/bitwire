//! The scope `api.hello` grants (ARCHITECTURE §9.1): each token carries
//! the set of scopes it may be granted, with no order among them, and a
//! default for a hello that asks for none. The session token may be granted
//! `admin`, `read` or `capture` (default `admin`); the capture token
//! `capture` alone.

use bw_core::api::{ErrorKind, Response};
use serde_json::{Value, json};

use crate::support::{CAPTURE_TOKEN, Peer, TOKEN, URL, hello, server};

/// The methods a capture connection may call, written out.
const CAPTURE: [&str; 3] = ["api.hello", "engine.status", "job.add"];

fn kind(response: &Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

fn asking(token: &str, scope: &str) -> Value {
    let mut params = hello(token, &[1]);
    params["scope"] = json!(scope);
    params
}

/// A connection that said hello with `params`, and what it was granted.
async fn granted(params: Value) -> (Peer, Value) {
    let mut peer = Peer::start().await;
    let response = peer.call("api.hello", params).await;
    assert_eq!(response.error, None, "the hello was refused");
    (peer, response.result.expect("a result"))
}

/// Every method the OpenRPC document lists.
fn table() -> Vec<String> {
    bw_rpc::openrpc_document()["methods"]
        .as_array()
        .expect("methods")
        .iter()
        .map(|method| method["name"].as_str().expect("a name").to_owned())
        .collect()
}

#[tokio::test(start_paused = true)]
async fn the_capture_token_asking_for_nothing_is_granted_capture() {
    let (_, result) = granted(hello(CAPTURE_TOKEN, &[1])).await;

    assert_eq!(result["scope"], "capture");
    assert_eq!(result["methods"], json!(CAPTURE));
}

#[tokio::test(start_paused = true)]
async fn the_capture_token_asking_for_capture_is_granted_capture() {
    let (_, result) = granted(asking(CAPTURE_TOKEN, "capture")).await;

    assert_eq!(result["scope"], "capture");
    assert_eq!(result["methods"], json!(CAPTURE));
}

/// A hello `token` asking for `scope` is refused as not this token's, and
/// opens no session.
async fn refuses(token: &str, scope: &str) {
    let mut peer = Peer::start().await;

    let refused = peer.call("api.hello", asking(token, scope)).await;
    let after = peer.call("engine.status", Value::Null).await;

    let error = refused.error.expect("the hello was granted");
    assert_eq!(error.kind(), Some(ErrorKind::Forbidden), "asked for {scope}");
    assert_eq!(error.message, "scope not allowed for this token");
    assert_eq!(kind(&after), Some(ErrorKind::Unauthorized), "asked for {scope}");
}

#[tokio::test(start_paused = true)]
async fn the_capture_token_asking_for_any_other_scope_is_refused() {
    for asked in ["read", "control", "admin"] {
        refuses(CAPTURE_TOKEN, asked).await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_session_token_is_granted_each_scope_of_its_set() {
    let (_, unasked) = granted(hello(TOKEN, &[1])).await;
    assert_eq!(unasked["scope"], "admin");

    for asked in ["admin", "read", "capture"] {
        let (_, result) = granted(asking(TOKEN, asked)).await;

        assert_eq!(result["scope"], asked);
    }
}

#[tokio::test(start_paused = true)]
async fn the_session_token_asking_for_control_is_refused() {
    refuses(TOKEN, "control").await;
}

#[tokio::test(start_paused = true)]
async fn a_capture_connection_may_neither_probe_nor_refresh_a_source() {
    let (mut peer, _) = granted(hello(CAPTURE_TOKEN, &[1])).await;

    let probed = peer.call("job.probe", json!({ "input": URL })).await;
    let refreshed = peer
        .call("job.refreshSource", json!({ "id": "a-job", "input": URL }))
        .await;

    assert_eq!(kind(&probed), Some(ErrorKind::Forbidden));
    assert_eq!(kind(&refreshed), Some(ErrorKind::Forbidden));
}

#[tokio::test(start_paused = true)]
async fn a_scope_asked_for_is_the_one_served() {
    let (mut read, _) = granted(asking(TOKEN, "read")).await;
    let (mut capture, result) = granted(asking(TOKEN, "capture")).await;

    let paused = read.call("job.pause", json!({})).await;
    let listed = capture.call("job.list", json!({})).await;

    assert_eq!(kind(&paused), Some(ErrorKind::Forbidden));
    assert_eq!(kind(&listed), Some(ErrorKind::Forbidden));
    assert_eq!(result["methods"], json!(CAPTURE));
}

#[tokio::test(start_paused = true)]
async fn an_unknown_scope_is_invalid_params_and_opens_no_session() {
    let mut peer = Peer::start().await;

    let refused = peer.call("api.hello", asking(TOKEN, "root")).await;
    let after = peer.call("engine.status", Value::Null).await;

    assert_eq!(kind(&refused), Some(ErrorKind::InvalidParams));
    assert_eq!(kind(&after), Some(ErrorKind::Unauthorized));
}

/// Wrong in its last character, so as long as `token`.
fn near(token: &str) -> String {
    let cut = &token[..token.len() - 1];
    let last = if token.ends_with('0') { '1' } else { '0' };
    format!("{cut}{last}")
}

#[tokio::test(start_paused = true)]
async fn every_wrong_token_gets_the_answer_a_wrong_session_token_gets() {
    let mut peer = Peer::start().await;
    let refusal = |response: Response| {
        response
            .error
            .map(|error| (error.code, error.message, error.data))
    };
    let expected = refusal(peer.call("api.hello", hello(&near(TOKEN), &[1])).await);
    let wrong = [
        String::new(),
        near(CAPTURE_TOKEN),
        CAPTURE_TOKEN[..CAPTURE_TOKEN.len() - 1].to_owned(),
        format!("{CAPTURE_TOKEN}0"),
        format!("{CAPTURE_TOKEN}{TOKEN}"),
        CAPTURE_TOKEN.to_uppercase(),
    ];

    for token in wrong {
        let answer = peer.call("api.hello", asking(&token, "capture")).await;

        assert_eq!(refusal(answer), expected, "for {token:?}");
    }
    let after = peer.call("engine.status", Value::Null).await;
    assert_eq!(kind(&after), Some(ErrorKind::Unauthorized));
    let (code, message, _) = expected.expect("refused");
    assert_eq!((code, message.as_str()), (1001, "invalid token"));
}

#[tokio::test(start_paused = true)]
async fn a_capture_connection_is_refused_every_method_but_its_own() {
    let (mut peer, _) = granted(hello(CAPTURE_TOKEN, &[1])).await;

    for name in table().iter().filter(|name| *name != "api.hello") {
        let response = peer.call(name, json!({})).await;

        let is_refused = kind(&response) == Some(ErrorKind::Forbidden);
        assert_eq!(is_refused, !CAPTURE.contains(&name.as_str()), "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_server_config_shows_neither_token() {
    let config = server(Default::default(), Default::default()).await;

    let shown = format!("{config:?}");

    assert!(!shown.contains(TOKEN), "{shown}");
    assert!(!shown.contains(CAPTURE_TOKEN), "{shown}");
}
