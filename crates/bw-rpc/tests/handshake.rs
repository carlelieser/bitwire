use std::sync::Arc;

use bw_core::api::{ErrorKind, Id, Request, Response, frame_header, frame_len};
use bw_rpc::{ServerConfig, serve_connection};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const TOKEN: &str = "0123456789abcdef";

struct Peer(DuplexStream);

impl Peer {
    fn start() -> Self {
        let (client, server) = tokio::io::duplex(64 * 1024);
        let config = Arc::new(ServerConfig {
            token: TOKEN.into(),
            engine_version: "9.9.9".into(),
        });
        tokio::spawn(serve_connection(server, config));
        Self(client)
    }

    async fn send_raw(&mut self, message: &[u8]) {
        self.0
            .write_all(&frame_header(message.len()).unwrap())
            .await
            .unwrap();
        self.0.write_all(message).await.unwrap();
    }

    async fn receive(&mut self) -> Response {
        let mut header = [0; 4];
        self.0.read_exact(&mut header).await.unwrap();
        let mut body = vec![0; frame_len(header).unwrap()];
        self.0.read_exact(&mut body).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    async fn call(&mut self, id: i64, method: &str, params: Value) -> Response {
        let request = Request::new(Id::Number(id), method, params);
        self.send_raw(&serde_json::to_vec(&request).unwrap()).await;
        self.receive().await
    }
}

fn hello(token: &str, versions: &[u32]) -> Value {
    json!({ "token": token, "client": { "name": "test", "version": "0" }, "versions": versions })
}

fn error_kind(response: &Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

#[tokio::test]
async fn hello_with_the_token_grants_admin() {
    let mut peer = Peer::start();

    let response = peer.call(1, "api.hello", hello(TOKEN, &[1])).await;

    assert_eq!(response.id, Some(Id::Number(1)));
    assert_eq!(
        response.result,
        Some(json!({ "version": 1, "engine": "9.9.9", "scope": "admin" }))
    );
}

#[tokio::test]
async fn calls_before_hello_are_unauthorized() {
    let mut peer = Peer::start();

    let response = peer.call(1, "engine.status", Value::Null).await;

    assert_eq!(error_kind(&response), Some(ErrorKind::Unauthorized));
}

#[tokio::test]
async fn wrong_tokens_are_unauthorized_and_leave_the_session_closed() {
    let mut peer = Peer::start();

    let wrong = peer.call(1, "api.hello", hello("0123456789abcdeX", &[1])).await;
    let after = peer.call(2, "engine.status", Value::Null).await;

    assert_eq!(error_kind(&wrong), Some(ErrorKind::Unauthorized));
    assert_eq!(error_kind(&after), Some(ErrorKind::Unauthorized));
}

#[tokio::test]
async fn no_common_version_is_version_unsupported() {
    let mut peer = Peer::start();

    let response = peer.call(1, "api.hello", hello(TOKEN, &[2, 3])).await;

    assert_eq!(error_kind(&response), Some(ErrorKind::VersionUnsupported));
}

#[tokio::test]
async fn after_hello_unknown_methods_are_not_found() {
    let mut peer = Peer::start();
    peer.call(1, "api.hello", hello(TOKEN, &[1])).await;

    let unknown = peer.call(2, "job.teleport", Value::Null).await;
    let again = peer.call(3, "api.hello", hello(TOKEN, &[1])).await;

    assert_eq!(error_kind(&unknown), Some(ErrorKind::MethodNotFound));
    assert_eq!(error_kind(&again), Some(ErrorKind::InvalidRequest));
}

#[tokio::test]
async fn malformed_json_is_a_parse_error_with_null_id() {
    let mut peer = Peer::start();

    peer.send_raw(b"{not json").await;
    let response = peer.receive().await;

    assert_eq!(response.id, None);
    assert_eq!(error_kind(&response), Some(ErrorKind::ParseError));
}

#[tokio::test]
async fn bad_params_are_invalid_params() {
    let mut peer = Peer::start();

    let response = peer.call(1, "api.hello", json!({ "token": TOKEN })).await;

    assert_eq!(error_kind(&response), Some(ErrorKind::InvalidParams));
}
