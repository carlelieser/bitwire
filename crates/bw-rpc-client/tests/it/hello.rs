//! Opening a session: the token files, and the scope a hello asks for.

use std::path::Path;

use bw_core::api::{ClientInfo, Scope, frame_header, frame_len};
use bw_core::paths;
use bw_rpc_client::{Client, ClientError, read_capture_token, read_token};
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
async fn a_scoped_hello_granted_another_scope_is_refused() {
    let (stream, mut engine) = tokio::io::duplex(64 * 1024);
    let mut client = Client::over(stream);
    let script = tokio::spawn(async move { welcome(&mut engine, "admin").await });

    let hello = client.hello_scoped("t0ken", client_info(), Scope::Read).await;

    script.await.expect("script");
    let refused = hello.expect_err("a wider scope was taken");
    assert!(matches!(refused, ClientError::Protocol(_)), "{refused:?}");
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

/// Writes `text` to `path`, created with `mode` on Unix.
fn write(path: &Path, text: &str, mode: u32) {
    let mut options = std::fs::File::options();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, mode);
    #[cfg(not(unix))]
    let _ = mode;
    let mut file = options.open(path).expect("a file");
    std::io::Write::write_all(&mut file, text.as_bytes()).expect("written");
}

#[test]
fn each_token_is_read_from_its_own_file() {
    let data = tempfile::tempdir().expect("a folder");
    write(&paths::token(data.path()), "s3ssion\n", 0o600);
    write(&paths::capture_token(data.path()), "c4pture\n", 0o600);

    let capture = read_capture_token(data.path()).expect("capture token");
    let session = read_token(data.path()).expect("session token");

    assert_eq!((capture.as_str(), session.as_str()), ("c4pture", "s3ssion"));
}

#[cfg(unix)]
#[test]
fn a_capture_token_file_others_may_read_is_refused() {
    let data = tempfile::tempdir().expect("a folder");
    let file = paths::capture_token(data.path());

    for mode in [0o644, 0o640, 0o604, 0o700] {
        write(&file, "c4pture", mode);
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(mode)).expect("mode");

        let refused = read_capture_token(data.path()).expect_err("a loose file was read");

        assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied, "{mode:o}");
        assert!(!refused.to_string().contains("c4pture"), "{refused}");
    }
}
