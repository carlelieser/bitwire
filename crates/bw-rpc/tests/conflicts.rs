//! A `job.add` entry's own conflict policy, and the `file_exists` failure,
//! over the wire. The first job is complete before the second is added.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL};

const BODY: &[u8] = b"twelve bytes";

/// Adds `entry`, as a repeat of an existing input, and waits, on a
/// subscription opened here, for it to settle in `state`.
async fn settled(peer: &mut Peer, entry: Value, state: &str) -> Value {
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let params = json!({ "inputs": [entry], "onDuplicate": "add" });
    let added = peer.ok("job.add", params).await;
    let id = added["jobs"][0]["id"].clone();
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == state {
            return event["job"].clone();
        }
    }
}

/// A peer whose engine has finished `URL`'s file once.
async fn with_a_finished_file() -> (Peer, Value) {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let first = settled(&mut peer, json!(URL), "complete").await;
    (peer, first)
}

#[tokio::test(start_paused = true)]
async fn an_entry_that_overwrites_keeps_the_name_of_the_file_it_replaces() {
    let (mut peer, first) = with_a_finished_file().await;

    let entry = json!({ "input": URL, "conflict": "overwrite" });
    let second = settled(&mut peer, entry, "complete").await;

    assert_eq!(second["name"], first["name"]);
}

#[tokio::test(start_paused = true)]
async fn an_entry_that_skips_fails_with_file_exists() {
    let (mut peer, first) = with_a_finished_file().await;

    let entry = json!({ "input": URL, "conflict": "skip" });
    let second = settled(&mut peer, entry, "failed").await;

    assert_eq!(second["name"], first["name"]);
    assert_eq!(second["error"]["kind"], "file_exists");
}
