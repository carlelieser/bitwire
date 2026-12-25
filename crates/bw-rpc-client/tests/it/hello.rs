//! Opening a session: the token files, and the scope a hello asks for.

use bw_core::api::{ClientInfo, Scope, frame_header, frame_len};
use bw_core::paths;
use bw_rpc_client::{Client, read_capture_token, read_token};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

fn client_info() -> ClientInfo {
    ClientInfo {
        name: "test".into(),
        version: "0".into(),
    }
}

/// Reads one request and answers it as a hello granting `scope`.
async fn welcome(engine: &mut DuplexStream, scope: &str) -> Value {
    let mut header = [0; 4];
    engine.read_exact(&mut header).await.expect("read");
    let mut body = vec![0; frame_len(header).expect("frame")];
    engine.read_exact(&mut body).await.expect("read");
    let request: Value = serde_json::from_slice(&body).expect("JSON");
    let result = json!({ "version": 1, "engine": "9.9.9", "scope": scope, "methods": [] });
    let reply = json!({ "jsonrpc": "2.0", "id": request["id"], "result": result });
    let bytes = serde_json::to_vec(&reply).expect("JSON");
    engine
        .write_all(&frame_header(bytes.len()).expect("frame"))
        .await
        .expect("write");
    engine.write_all(&bytes).await.expect("write");
    request
}

#[tokio::test]
async fn a_scoped_hello_asks_for_its_scope() {
    let (stream, mut engine) = tokio::io::duplex(64 * 1024);
    let mut client = Client::over(stream);
    let script = tokio::spawn(async move { welcome(&mut engine, "capture").await });

    let hello = client.hello_scoped("t0ken", client_info(), Scope::Capture).await;

    let request = script.await.expect("script");
    assert_eq!(request["params"]["scope"], "capture");
    assert_eq!(request["params"]["token"], "t0ken");
    assert_eq!(hello.expect("hello").scope, Scope::Capture);
}

#[tokio::test]
async fn a_plain_hello_asks_for_no_scope() {
    let (stream, mut engine) = tokio::io::duplex(64 * 1024);
    let mut client = Client::over(stream);
    let script = tokio::spawn(async move { welcome(&mut engine, "admin").await });

    client.hello("t0ken", client_info()).await.expect("hello");

    let request = script.await.expect("script");
    let params = request["params"].as_object().expect("params");
    assert!(!params.contains_key("scope"), "{params:?}");
}

#[test]
fn each_token_is_read_from_its_own_file() {
    let data = tempfile::tempdir().expect("a folder");
    std::fs::write(paths::token(data.path()), "s3ssion\n").expect("session token");
    std::fs::write(paths::capture_token(data.path()), "c4pture\n").expect("capture token");

    let capture = read_capture_token(data.path()).expect("capture token");
    let session = read_token(data.path()).expect("session token");

    assert_eq!((capture.as_str(), session.as_str()), ("c4pture", "s3ssion"));
}
