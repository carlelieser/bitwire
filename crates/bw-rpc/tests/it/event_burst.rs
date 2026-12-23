//! A burst of `job.added` that a subscriber does not read: the engine
//! keeps a bounded buffer for it and tells it to resync (ARCHITECTURE
//! §9.4), however many jobs one call added; and an event too large for a
//! message, sent as a resync. The buffers and the message bound are set
//! small, so each is passed with a few jobs.

use std::sync::Arc;
use std::time::Duration;

use bw_core::api::listing::Listing;
use bw_core::api::{frame_header, frame_len};
use bw_rpc::{Bounds, ServerConfig, serve_connection};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use crate::support::{Setup, TOKEN, boot, hello};

/// Longer than anything here waits for; time is paused, so it passes only
/// once nothing but time is left to happen.
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

/// The bytes the pipe between client and server holds: about two
/// messages, so a client that does not read soon holds the server's writes.
const PIPE_BYTES: usize = 2 * 1024;
/// The events each subscriber's buffer holds here.
const SUBSCRIBER_EVENTS: usize = 8;
/// The messages each connection holds here while its client does not read.
const OUTBOUND_MESSAGES: usize = 2;

/// A connection that reads only when told to.
struct Connection {
    stream: DuplexStream,
    next_id: i64,
}

impl Connection {
    async fn open(config: &Arc<ServerConfig>) -> Self {
        let (client, server) = tokio::io::duplex(PIPE_BYTES);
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

/// A subscriber to `job.added`, and a connection with a paused queue to
/// add to, on a server with `bounds`.
async fn watched(bounds: Bounds) -> (Connection, Connection, Value) {
    let setup = Setup {
        bounds: Bounds {
            outbound_messages: OUTBOUND_MESSAGES,
            ..bounds
        },
        subscriber_buffer: Some(SUBSCRIBER_EVENTS),
        ..Setup::default()
    };
    let config = boot(Arc::default(), Arc::default(), setup).await;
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
    let (mut watcher, mut adder, held) = watched(Bounds::default()).await;
    // More than the subscriber's buffer and the connection's queue hold together.
    let burst = 2 * (SUBSCRIBER_EVENTS + OUTBOUND_MESSAGES);
    let inputs: Vec<String> = (0..burst)
        .map(|index| format!("https://example.com/{index}.bin"))
        .collect();

    // The add answers once it has announced every job, all while the watcher read nothing.
    let added = adder
        .call(
            "job.add",
            json!({ "inputs": inputs, "options": { "queue": held["id"] } }),
        )
        .await;
    assert_eq!(added["addedCount"], json!(burst));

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
        announced < SUBSCRIBER_EVENTS,
        "{announced} announced before the resync"
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_whose_event_would_not_fit_a_message_is_announced_as_a_resync() {
    let max_message_bytes = 4_096;
    let bounds = Bounds {
        max_message_bytes,
        listing: Listing {
            max_entries: 1,
            max_bytes: 64,
            ..Listing::default()
        },
        ..Bounds::default()
    };
    let (mut watcher, mut adder, held) = watched(bounds).await;
    // The call fits a message; the job's view, which holds the link and more, does not.
    let base = "https://example.com/long.bin?sig=";
    let link = format!("{base}{}", "s".repeat(max_message_bytes - 200 - base.len()));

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

#[test]
fn the_engines_buffers_are_the_documented_ones() {
    assert_eq!(bw_core::api::events::SUBSCRIBER_BUFFER, 1_024);
    assert_eq!(Bounds::default().outbound_messages, bw_rpc::OUTBOUND_BUFFER);
    assert_eq!(bw_rpc::OUTBOUND_BUFFER, 256);
}
