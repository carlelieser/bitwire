//! `job.add` rows with an add key (ARCHITECTURE §9.2): a row sent again is
//! answered with the job it added, a key sent with another row is refused
//! naming `key`, and a forgotten job's key adds anew.

use crate::support::{Peer, URL};
use serde_json::{Value, json};

const KEY: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f0";
const OTHER_KEY: &str = "00112233445566778899AABBCCDDEEFF";
const OTHER: &str = "https://example.com/other.bin";

fn keyed(input: &str, key: &str) -> Value {
    json!({ "input": input, "key": key, "options": { "maxConnections": 4 } })
}

/// The result of an add, or `null` when it was refused, so a refusal
/// fails the assertion that reads it.
async fn answer(peer: &mut Peer, params: Value) -> Value {
    peer.call("job.add", params).await.result.unwrap_or_default()
}

/// The data of a call's refusal, if it was refused.
async fn refusal(peer: &mut Peer, params: Value) -> Option<Value> {
    peer.call("job.add", params).await.error.map(|error| error.data)
}

async fn job_count(peer: &mut Peer) -> Option<usize> {
    peer.ok("job.list", json!({})).await["jobs"]
        .as_array()
        .map(Vec::len)
}

#[tokio::test(start_paused = true)]
async fn a_row_sent_again_is_answered_with_its_job_and_adds_nothing() {
    let mut peer = Peer::ready().await;
    let first = peer.ok("job.add", json!({ "inputs": [keyed(URL, KEY)] })).await;
    let id = &first["ids"][0];

    let again = answer(&mut peer, json!({ "inputs": [keyed(URL, KEY)] })).await;

    assert_eq!(again["addedCount"], 0);
    assert_eq!(again["sameAdd"], json!([{ "index": 0, "id": id }]));
    assert_eq!(job_count(&mut peer).await, Some(1));
}

#[tokio::test(start_paused = true)]
async fn a_key_sent_with_a_changed_option_is_refused_naming_it() {
    let mut peer = Peer::ready().await;
    peer.ok("job.add", json!({ "inputs": [keyed(URL, KEY)] })).await;
    let changed = json!({ "input": URL, "key": KEY, "options": { "maxConnections": 5 } });

    let refused = refusal(&mut peer, json!({ "inputs": [keyed(OTHER, OTHER_KEY), changed] })).await;

    let at = json!({ "kind": "invalid_params", "field": "key", "path": "inputs[1].key" });
    assert_eq!(refused, Some(at));
    assert_eq!(job_count(&mut peer).await, Some(1));
}

#[tokio::test(start_paused = true)]
async fn an_edit_of_the_job_leaves_its_row_the_same_add() {
    let mut peer = Peer::ready().await;
    let held = peer
        .ok("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    peer.ok("queue.pause", json!({ "id": held["id"] })).await;
    let add = json!({ "inputs": [keyed(URL, KEY)], "options": { "queue": held["id"] } });
    let first = peer.ok("job.add", add.clone()).await;
    let id = first["ids"][0].clone();
    peer.ok("job.update", json!({ "id": id, "maxConnections": 8 }))
        .await;

    let again = answer(&mut peer, add).await;

    assert_eq!(again["sameAdd"], json!([{ "index": 0, "id": id }]));
}

#[tokio::test(start_paused = true)]
async fn a_forgotten_jobs_key_adds_anew() {
    let mut peer = Peer::ready().await;
    let first = peer.ok("job.add", json!({ "inputs": [keyed(URL, KEY)] })).await;
    peer.ok("job.forget", json!({ "ids": [first["ids"][0]] })).await;

    let again = peer.ok("job.add", json!({ "inputs": [keyed(URL, KEY)] })).await;

    assert_eq!(again["addedCount"], 1);
    assert_ne!(again["ids"][0], first["ids"][0]);
    assert_eq!(again.get("sameAdd"), None);
}

#[tokio::test(start_paused = true)]
async fn a_two_row_add_sent_again_after_a_lost_reply_adds_nothing_twice() {
    let mut peer = Peer::ready().await;
    let rows = json!({ "inputs": [keyed(URL, KEY), keyed(OTHER, OTHER_KEY)] });
    let lost = peer.ok("job.add", rows.clone()).await;

    let again = answer(&mut peer, rows).await;

    assert_eq!(again["addedCount"], 0);
    let same = json!([{ "index": 0, "id": lost["ids"][0] }, { "index": 1, "id": lost["ids"][1] }]);
    assert_eq!(again["sameAdd"], same);
    assert_eq!(job_count(&mut peer).await, Some(2));
}

#[tokio::test(start_paused = true)]
async fn a_key_given_twice_in_one_call_or_not_one_adds_nothing() {
    let mut peer = Peer::ready().await;
    let twice = json!({ "inputs": [keyed(URL, KEY), keyed(OTHER, KEY)] });
    let malformed = json!({ "inputs": [keyed(URL, OTHER_KEY), keyed(OTHER, "0f1e")] });

    let repeated = refusal(&mut peer, twice).await;
    let unparsed = refusal(&mut peer, malformed).await;

    let at = json!({ "kind": "invalid_params", "field": "key", "path": "inputs[1].key" });
    assert_eq!(repeated, Some(at.clone()));
    assert_eq!(unparsed, Some(at));
    assert_eq!(job_count(&mut peer).await, Some(0));
}
