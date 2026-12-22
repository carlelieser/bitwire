//! A consumer that does not read its notifications: the client stops
//! reading the connection once 1,024 wait, and a call made then fails
//! rather than wait for a reply it cannot read.
//!
//! Each test runs on one thread with paused time: the clock moves only
//! once every task is parked, so a timeout that fires shows the reader
//! has stopped, and broken code fails fast instead of hanging.

use std::time::Duration;

use bw_core::api::{frame_header, frame_len};
use bw_rpc_client::{Client, ClientError};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const QUEUED: u64 = 1024;
const LONG: Duration = Duration::from_secs(3600);

fn frame(message: &Value) -> Vec<u8> {
    let bytes = serde_json::to_vec(message).expect("JSON");
    let mut framed = frame_header(bytes.len()).expect("frame").to_vec();
    framed.extend(bytes);
    framed
}

fn notifications(seqs: std::ops::Range<u64>) -> Vec<u8> {
    let each = seqs
        .map(|seq| frame(&json!({ "jsonrpc": "2.0", "method": "job.progress", "params": { "seq": seq } })));
    each.flatten().collect()
}

async fn request(engine: &mut DuplexStream) -> Value {
    let mut header = [0; 4];
    engine.read_exact(&mut header).await.expect("read");
    let mut body = vec![0; frame_len(header).expect("frame")];
    engine.read_exact(&mut body).await.expect("read");
    serde_json::from_slice(&body).expect("JSON")
}

async fn take_seqs(client: &mut Client, count: u64) -> Vec<u64> {
    let mut seqs = Vec::new();
    for _ in 0..count {
        let notification = client.notification().await.expect("notification");
        seqs.push(notification.params["seq"].as_u64().expect("seq"));
    }
    seqs
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_stops_reading_the_connection_until_the_consumer_takes_notifications() {
    let (client, mut engine) = tokio::io::duplex(4096);
    let mut client = Client::over(client);
    let total = QUEUED + 200;
    let mut writing = tokio::spawn(async move {
        engine.write_all(&notifications(0..total)).await.expect("write");
        engine
    });

    let stalled = tokio::time::timeout(LONG, &mut writing).await;
    assert!(
        stalled.is_err(),
        "the engine wrote every notification to a consumer that read none"
    );

    let seqs = tokio::time::timeout(LONG, take_seqs(&mut client, total)).await;
    let _engine = tokio::time::timeout(LONG, writing)
        .await
        .expect("written")
        .expect("writer");
    assert_eq!(seqs.expect("every notification"), (0..total).collect::<Vec<_>>());
}

#[tokio::test(start_paused = true)]
async fn a_call_made_while_the_queue_is_full_fails_with_the_connection() {
    let (client, mut engine) = tokio::io::duplex(64 * 1024);
    let mut client = Client::over(client);
    engine
        .write_all(&notifications(0..QUEUED + 1))
        .await
        .expect("write");

    let calling = async {
        let call = client.call("job.list", json!({}));
        tokio::time::timeout(LONG, call).await
    };
    let (called, asked) = tokio::join!(calling, request(&mut engine));

    assert_eq!(asked["method"], "job.list");
    let failed = called.expect("the call waited for a reply it could not read");
    assert!(matches!(failed, Err(ClientError::Protocol(_))), "{failed:?}");
    assert_eq!(
        take_seqs(&mut client, QUEUED).await,
        (0..QUEUED).collect::<Vec<_>>()
    );
    let after = client.notification().await;
    assert!(matches!(after, Err(ClientError::Protocol(_))), "{after:?}");
}
