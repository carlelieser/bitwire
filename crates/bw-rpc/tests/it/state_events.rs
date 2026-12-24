//! `job.state` tells each change once, in order, with its own `previous`
//! and `current`: a subscriber that is slow to be told of a job's changes
//! is told every one, and each names the states of the change, not the
//! job's state when it is sent.

use std::sync::Arc;
use std::time::Duration;

use bw_core::api::{frame_header, frame_len};
use bw_rpc::{Bounds, ServerConfig, serve_connection};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use crate::support::{Example, Setup, TOKEN, URL, boot, hello};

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

    /// Reads until an event `is_last`; the `job.state` events told of `id`
    /// on the way.
    async fn changes_until(&mut self, id: &Value, is_last: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut changes = Vec::new();
        loop {
            let told = self.read().await;
            if told["method"] == "job.state" && told["params"]["id"] == *id {
                changes.push(told["params"].clone());
            }
            if is_last(&told) {
                return changes;
            }
        }
    }
}

/// The `(previous, current)` of each change.
fn pairs(changes: &[Value]) -> Vec<(String, String)> {
    let name = |state: &Value| state.as_str().expect("a state").to_owned();
    changes
        .iter()
        .map(|change| (name(&change["previous"]), name(&change["current"])))
        .collect()
}

/// A subscriber whose feed is held in a send, and a connection to add with.
async fn held_subscriber_and_adder(protocol: Arc<Example>) -> (Connection, Connection) {
    let setup = Setup {
        bounds: Bounds {
            outbound_messages: 1,
            ..Bounds::default()
        },
        ..Setup::default()
    };
    let config = boot(protocol, Arc::default(), setup).await;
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

/// Holds the slow subscriber, until `queue.create` of "After" is told.
async fn told_after(slow: &mut Connection, adder: &mut Connection, id: &Value) -> Vec<Value> {
    adder
        .call("queue.create", json!({ "name": "After", "maxActive": 1 }))
        .await;
    slow.changes_until(id, |told| told["params"]["queue"]["name"] == "After")
        .await
}

fn assert_chain(told: &[(String, String)]) {
    for pair in told.windows(2) {
        assert_eq!(pair[0].1, pair[1].0, "a gap in {told:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_that_failed_before_its_first_change_was_told_is_told_each_change_with_its_own_current() {
    let (mut slow, mut adder) = held_subscriber_and_adder(Arc::default()).await;
    let added = adder.call("job.add", json!({ "inputs": [URL] })).await;
    let id = added["jobs"][0]["id"].clone();
    adder
        .changes_until(&id, |told| told["params"]["current"] == "failed")
        .await;
    let told = pairs(&told_after(&mut slow, &mut adder, &id).await);

    let pair = |from: &str, to: &str| (from.to_owned(), to.to_owned());
    assert_eq!(
        told,
        [pair("queued", "starting"), pair("starting", "failed")],
        "told {told:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_that_completed_and_was_removed_at_once_is_told_completed_without_a_job_and_by_name() {
    let protocol = Arc::<Example>::default();
    protocol.serve(URL, b"twelve bytes");
    let (mut slow, mut adder) = held_subscriber_and_adder(protocol).await;
    let added = adder.call("job.add", json!({ "inputs": [URL] })).await;
    let id = added["jobs"][0]["id"].clone();
    adder
        .changes_until(&id, |told| told["params"]["current"] == "complete")
        .await;
    adder.call("job.remove", json!({ "ids": [id] })).await;
    let changes = told_after(&mut slow, &mut adder, &id).await;

    let completed: Vec<&Value> = changes
        .iter()
        .filter(|change| change["current"] == "complete")
        .collect();
    assert_eq!(completed.len(), 1, "told {changes:?}");
    assert!(completed[0].get("job").is_none(), "told {changes:?}");
    assert_eq!(completed[0]["name"], "file.bin", "told {changes:?}");
    assert_chain(&pairs(&changes));
}

#[tokio::test(start_paused = true)]
async fn a_job_paused_and_resumed_at_once_is_told_both_changes_in_a_chain() {
    let (mut slow, mut adder) = held_subscriber_and_adder(Arc::default()).await;
    let held = adder
        .call("queue.create", json!({ "name": "Parked", "maxActive": 1 }))
        .await;
    adder.call("queue.pause", json!({ "id": held["id"] })).await;
    let added = adder
        .call(
            "job.add",
            json!({ "inputs": [URL], "options": { "queue": held["id"] } }),
        )
        .await;
    let id = added["jobs"][0]["id"].clone();
    adder.call("job.pause", json!({ "ids": [id] })).await;
    adder.call("job.resume", json!({ "ids": [id] })).await;
    let told = pairs(&told_after(&mut slow, &mut adder, &id).await);

    let pair = |from: &str, to: &str| (from.to_owned(), to.to_owned());
    assert_eq!(
        told,
        [pair("queued", "paused"), pair("paused", "queued")],
        "told {told:?}"
    );
    assert_chain(&told);
}

#[tokio::test(start_paused = true)]
async fn a_failure_retried_at_once_is_told_with_its_own_error_while_the_job_shows_the_retry() {
    let (mut slow, mut adder) = held_subscriber_and_adder(Arc::default()).await;
    let parked = adder
        .call("queue.create", json!({ "name": "Parked", "maxActive": 1 }))
        .await;
    let added = adder
        .call(
            "job.add",
            json!({ "inputs": [URL], "options": { "queue": parked["id"] } }),
        )
        .await;
    let id = added["jobs"][0]["id"].clone();
    adder
        .changes_until(&id, |told| told["params"]["current"] == "failed")
        .await;
    adder.call("queue.pause", json!({ "id": parked["id"] })).await;
    adder.call("job.retry", json!({ "ids": [id] })).await;
    let changes = told_after(&mut slow, &mut adder, &id).await;

    let failures: Vec<&Value> = changes
        .iter()
        .filter(|change| change["current"] == "failed")
        .collect();
    assert_eq!(failures.len(), 1, "told {changes:?}");
    let failure = failures[0];
    assert!(failure["error"]["kind"].is_string(), "told {changes:?}");
    assert_eq!(failure["job"]["state"], "queued", "told {changes:?}");
    assert!(failure["job"].get("error").is_none(), "told {changes:?}");
    assert_chain(&pairs(&changes));
}
