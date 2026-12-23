//! A burst of `job.added` that a subscriber does not read: the engine
//! keeps a bounded buffer for it and tells it to resync (ARCHITECTURE
//! §9.4), however many jobs one call added; and an event too large for a
//! message, sent as a resync.

use std::sync::Arc;
use std::time::Duration;

use bw_core::api::add::MAX_ADD_ROWS;
use bw_core::api::{MAX_FRAME_LEN, frame_header, frame_len};
use bw_rpc::{ServerConfig, serve_connection};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use crate::support::{TOKEN, hello, server};

/// The engine's buffer of events for each subscriber.
const SUBSCRIBER_BUFFER: usize = 1_024;

/// Longer than anything here waits for; time is paused, so it passes only
/// once nothing but time is left to happen.
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

/// A connection that reads only when told to.
struct Connection {
    stream: DuplexStream,
    next_id: i64,
}

impl Connection {
    async fn open(config: &Arc<ServerConfig>) -> Self {
        let (client, server) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve_connection(server, Arc::clone(config)));
        let mut connection = Self {
            stream: client,
            next_id: 0,
        };
        connection.call("api.hello", hello(TOKEN, &[1])).await;
        connection
    }

    async fn read(&mut self) -> Value {
        let read = async {
            let mut header = [0; 4];
            self.stream.read_exact(&mut header).await.expect("a header");
            let mut body = vec![0; frame_len(header).expect("a frame")];
            self.stream.read_exact(&mut body).await.expect("a body");
            serde_json::from_slice(&body).expect("JSON")
        };
        tokio::time::timeout(PATIENCE, read).await.expect("a message")
    }

    /// The call's result; the connection carries nothing else before it.
    async fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let request = json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params });
        let bytes = serde_json::to_vec(&request).expect("request");
        self.stream
            .write_all(&frame_header(bytes.len()).expect("header"))
            .await
            .expect("write");
        self.stream.write_all(&bytes).await.expect("write");
        let reply = self.read().await;
        assert!(reply["error"].is_null(), "{method} failed: {reply}");
        reply["result"].clone()
    }
}

/// A subscriber to `job.added`, and a connection with a paused queue to add to.
async fn watched() -> (Connection, Connection, Value) {
    let config = server(Arc::default(), Arc::default()).await;
    let mut watcher = Connection::open(&config).await;
    watcher
        .call("events.subscribe", json!({ "kinds": ["job.added"] }))
        .await;
    let mut adder = Connection::open(&config).await;
    let held = adder
        .call("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    adder.call("queue.pause", json!({ "id": held["id"] })).await;
    (watcher, adder, held)
}

#[tokio::test(start_paused = true)]
async fn a_subscriber_that_does_not_read_a_burst_is_told_to_resync() {
    let (mut watcher, mut adder, held) = watched().await;
    let inputs: Vec<String> = (0..MAX_ADD_ROWS)
        .map(|index| format!("https://example.com/{index}.bin"))
        .collect();

    // The add answers once it has announced every job, all while the watcher read nothing.
    let added = adder
        .call(
            "job.add",
            json!({ "inputs": inputs, "options": { "queue": held["id"] } }),
        )
        .await;
    assert_eq!(added["addedCount"], json!(MAX_ADD_ROWS));

    let mut announced = 0;
    loop {
        let notification = watcher.read().await;
        if notification["method"] == "events.resync" {
            break;
        }
        assert_eq!(notification["method"], "job.added");
        announced += 1;
    }
    assert!(
        announced < SUBSCRIBER_BUFFER,
        "{announced} announced before the resync"
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_whose_event_would_not_fit_a_message_is_announced_as_a_resync() {
    let (mut watcher, mut adder, held) = watched().await;
    // The call holds the link and 200 bytes; the job's view holds it and more.
    let base = "https://example.com/huge.bin?sig=";
    let link = format!("{base}{}", "s".repeat(MAX_FRAME_LEN - 200 - base.len()));

    let added = adder
        .call(
            "job.add",
            json!({ "inputs": [link], "options": { "queue": held["id"] } }),
        )
        .await;

    assert_eq!(added["ids"].as_array().map(Vec::len), Some(1));
    assert_eq!(added["jobs"], json!([]));
    assert_eq!(watcher.read().await["method"], "events.resync");
}
