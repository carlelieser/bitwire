//! Calls made at once on one client: each gets its own reply, in whatever
//! order the engine answers, and all learn when the connection ends.

use bw_core::api::{frame_header, frame_len};
use bw_rpc_client::{Client, ClientError};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

async fn request(engine: &mut DuplexStream) -> Value {
    let mut header = [0; 4];
    engine.read_exact(&mut header).await.expect("read");
    let mut body = vec![0; frame_len(header).expect("frame")];
    engine.read_exact(&mut body).await.expect("read");
    serde_json::from_slice(&body).expect("JSON")
}

async fn send(engine: &mut DuplexStream, message: Value) {
    let bytes = serde_json::to_vec(&message).expect("JSON");
    engine
        .write_all(&frame_header(bytes.len()).expect("frame"))
        .await
        .expect("write");
    engine.write_all(&bytes).await.expect("write");
}

#[tokio::test]
async fn a_reply_reaches_its_own_call_when_a_later_call_is_answered_first() {
    let (client, mut engine) = tokio::io::duplex(64 * 1024);
    let client = Client::over(client);
    let script = async {
        let slow = request(&mut engine).await;
        let quick = request(&mut engine).await;
        send(
            &mut engine,
            json!({ "jsonrpc": "2.0", "id": quick["id"], "result": "quick" }),
        )
        .await;
        send(
            &mut engine,
            json!({ "jsonrpc": "2.0", "id": slow["id"], "result": "slow" }),
        )
        .await;
    };

    let (slow, quick, ()) = tokio::join!(
        client.call("job.previewNames", json!({})),
        client.call("job.pause", json!({})),
        script,
    );

    assert_eq!(slow.expect("slow"), json!("slow"));
    assert_eq!(quick.expect("quick"), json!("quick"));
}

#[tokio::test]
async fn a_call_waiting_when_the_connection_ends_fails_as_closed_and_every_later_one_as_never_sent() {
    let (client, mut engine) = tokio::io::duplex(64 * 1024);
    let client = Client::over(client);
    let script = async {
        request(&mut engine).await;
        drop(engine);
    };

    let (waiting, ()) = tokio::join!(client.call("job.list", json!({})), script);
    let later = client.call("job.list", json!({})).await;

    assert!(matches!(waiting, Err(ClientError::Io(_))), "{waiting:?}");
    assert!(matches!(later, Err(ClientError::NotSent(_))), "{later:?}");
}
