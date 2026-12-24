//! `job.state` names a state the job was in when the change happened: a
//! subscriber that is slow to be told of a job's first changes is not told
//! the job's last state again for each of them.

use std::sync::Arc;
use std::time::Duration;

use bw_core::api::{frame_header, frame_len};
use bw_rpc::{Bounds, ServerConfig, serve_connection};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use crate::support::{Setup, TOKEN, URL, boot, hello};

/// Longer than anything here waits for; time is paused, so it passes only
/// once nothing but time is left to happen.
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);
/// About one message: a client that does not read holds the server's writes.
const PIPE_BYTES: usize = 512;
/// Enough `job.added` events to hold the slow subscriber's feed in a send.
const FILLERS: usize = 8;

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

    /// The call's result, skipping notifications that arrive first.
    async fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let bytes = serde_json::to_vec(&request).expect("request");
        let header = frame_header(bytes.len()).expect("header");
        self.stream.write_all(&header).await.expect("write");
        self.stream.write_all(&bytes).await.expect("write");
        loop {
            let reply = self.read().await;
            if reply["id"] == json!(id) {
                assert!(reply["error"].is_null(), "{method} failed: {reply}");
                return reply["result"].clone();
            }
        }
    }

    /// Reads until an event `is_last`; the states told of `id` on the way.
    async fn states_until(&mut self, id: &Value, is_last: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut states = Vec::new();
        loop {
            let told = self.read().await;
            if told["method"] == "job.state" && told["params"]["id"] == *id {
                states.push(told["params"]["job"]["state"].clone());
            }
            if is_last(&told) {
                return states;
            }
        }
    }
}

/// A subscriber whose feed is held in a send, and a connection to add with.
async fn held_subscriber_and_adder() -> (Connection, Connection) {
    let setup = Setup {
        bounds: Bounds {
            outbound_messages: 1,
            ..Bounds::default()
        },
        ..Setup::default()
    };
    let config = boot(Arc::default(), Arc::default(), setup).await;
    let mut slow = Connection::open(&config).await;
    slow.call(
        "events.subscribe",
        json!({ "kinds": ["job.added", "job.state", "queue.changed"] }),
    )
    .await;
    let mut adder = Connection::open(&config).await;
    adder
        .call("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let held = adder
        .call("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    adder.call("queue.pause", json!({ "id": held["id"] })).await;
    let fillers: Vec<String> = (0..FILLERS)
        .map(|index| format!("https://example.com/{index}.bin"))
        .collect();
    adder
        .call(
            "job.add",
            json!({ "inputs": fillers, "options": { "queue": held["id"] } }),
        )
        .await;
    (slow, adder)
}

#[tokio::test(start_paused = true)]
async fn a_job_that_failed_before_its_first_change_was_told_is_told_failed_once() {
    let (mut slow, mut adder) = held_subscriber_and_adder().await;
    let added = adder.call("job.add", json!({ "inputs": [URL] })).await;
    let id = added["jobs"][0]["id"].clone();
    adder
        .states_until(&id, |told| told["params"]["job"]["state"] == "failed")
        .await;
    adder
        .call("queue.create", json!({ "name": "After", "maxActive": 1 }))
        .await;
    let told = slow
        .states_until(&id, |told| told["params"]["queue"]["name"] == "After")
        .await;

    let failed = told.iter().filter(|state| *state == "failed").count();
    assert_eq!(failed, 1, "told {told:?}");
}
