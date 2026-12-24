use crate::support::{Peer, TOKEN, hello};
use bw_core::api::{ErrorKind, Id, Response};
use serde_json::{Value, json};

fn error_kind(response: &Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

#[tokio::test(start_paused = true)]
async fn hello_with_the_token_grants_admin() {
    let mut peer = Peer::start().await;

    let response = peer.call("api.hello", hello(TOKEN, &[1])).await;

    assert_eq!(response.id, Some(Id::Number(1)));
    let result = response.result.expect("a result");
    assert_eq!(result["version"], 1);
    assert_eq!(result["engine"], "9.9.9");
    assert_eq!(result["scope"], "admin");
}

#[tokio::test(start_paused = true)]
async fn hello_ignores_a_field_of_the_client_it_does_not_know() {
    let mut peer = Peer::start().await;
    let mut params = hello(TOKEN, &[1]);
    params["client"]["zzUnknown"] = json!(true);

    let response = peer.call("api.hello", params).await;

    assert_eq!(response.result.expect("a result")["version"], 1);
}

#[tokio::test(start_paused = true)]
async fn hello_lists_the_methods_the_router_serves_sorted() {
    let mut peer = Peer::start().await;

    let response = peer.call("api.hello", hello(TOKEN, &[1])).await;

    let listed = response.result.expect("a result")["methods"].clone();
    let mut table: Vec<String> = bw_rpc::openrpc_document()["methods"]
        .as_array()
        .expect("methods")
        .iter()
        .map(|method| method["name"].as_str().expect("a name").to_owned())
        .collect();
    table.sort();
    assert_eq!(listed, json!(table));
    assert!(table.len() <= bw_core::api::MAX_HELLO_METHODS);
    assert!(table.iter().any(|name| name == "plugin.list"));
}

#[tokio::test(start_paused = true)]
async fn calls_before_hello_are_unauthorized() {
    let mut peer = Peer::start().await;

    let response = peer.call("engine.status", Value::Null).await;

    assert_eq!(error_kind(&response), Some(ErrorKind::Unauthorized));
}

#[tokio::test(start_paused = true)]
async fn wrong_tokens_are_unauthorized_and_leave_the_session_closed() {
    let mut peer = Peer::start().await;

    let wrong = peer.call("api.hello", hello("0123456789abcdeX", &[1])).await;
    let after = peer.call("engine.status", Value::Null).await;

    assert_eq!(error_kind(&wrong), Some(ErrorKind::Unauthorized));
    assert_eq!(error_kind(&after), Some(ErrorKind::Unauthorized));
}

#[tokio::test(start_paused = true)]
async fn no_common_version_is_version_unsupported() {
    let mut peer = Peer::start().await;

    let response = peer.call("api.hello", hello(TOKEN, &[2, 3])).await;

    assert_eq!(error_kind(&response), Some(ErrorKind::VersionUnsupported));
}

#[tokio::test(start_paused = true)]
async fn after_hello_unknown_methods_are_not_found() {
    let mut peer = Peer::start().await;
    peer.call("api.hello", hello(TOKEN, &[1])).await;

    let unknown = peer.call("job.teleport", Value::Null).await;
    let again = peer.call("api.hello", hello(TOKEN, &[1])).await;

    assert_eq!(error_kind(&unknown), Some(ErrorKind::MethodNotFound));
    assert_eq!(error_kind(&again), Some(ErrorKind::InvalidRequest));
}

#[tokio::test(start_paused = true)]
async fn malformed_json_is_a_parse_error_with_null_id() {
    let mut peer = Peer::start().await;

    peer.send_raw(b"{not json").await;
    let response = peer.receive().await;

    assert_eq!(response.id, None);
    assert_eq!(error_kind(&response), Some(ErrorKind::ParseError));
}

#[tokio::test(start_paused = true)]
async fn bad_params_are_invalid_params() {
    let mut peer = Peer::start().await;

    let response = peer.call("api.hello", json!({ "token": TOKEN })).await;

    assert_eq!(error_kind(&response), Some(ErrorKind::InvalidParams));
}
