//! A job's own `downloadLimit`: given to `job.add` shared and per entry,
//! changed and cleared with `job.update`, shown in the job's view, and
//! refused out of range with the rule and where it is.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL};

const BODY: &[u8] = b"twelve bytes";
const OTHER: &str = "https://example.com/other.bin";
const THIRD: &str = "https://example.com/third.bin";

/// A peer whose default queue is paused, so jobs stay as they were added.
async fn held() -> Peer {
    let mut peer = Peer::ready().await;
    for url in [URL, OTHER, THIRD] {
        peer.serve(url, BODY);
    }
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    peer
}

fn out_of_range(path: &str) -> Value {
    json!({
        "kind": "invalid_input",
        "field": "downloadLimit",
        "path": path,
        "rule": { "name": "outOfRange", "min": 1_000, "max": 100_000_000_000_u64 },
    })
}

#[tokio::test(start_paused = true)]
async fn each_entry_takes_the_shared_limit_unless_it_gives_its_own() {
    let mut peer = held().await;
    let inputs = json!([
        URL,
        { "input": OTHER, "options": { "downloadLimit": 2_000_000 } },
        { "input": THIRD, "options": { "downloadLimit": null } },
    ]);

    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": inputs, "options": { "downloadLimit": 500_000 } }),
        )
        .await;

    let limits: Vec<Value> = (0..3)
        .map(|index| added["jobs"][index]["downloadLimit"].clone())
        .collect();
    assert_eq!(limits, [json!(500_000), json!(2_000_000), Value::Null]);
    let listed = peer.ok("job.list", json!({})).await;
    let mut listed: Vec<Value> = listed["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| job["downloadLimit"].clone())
        .collect();
    listed.sort_by_key(Value::to_string);
    assert_eq!(listed, [json!(2_000_000), json!(500_000), Value::Null]);
}

#[tokio::test(start_paused = true)]
async fn an_update_sets_and_clears_the_limit() {
    let mut peer = held().await;
    let added = peer.ok("job.add", json!({ "inputs": [URL] })).await;
    let id = added["jobs"][0]["id"].clone();
    assert!(added["jobs"][0].get("downloadLimit").is_none(), "none at first");

    let set = peer
        .ok("job.update", json!({ "id": id, "downloadLimit": 1_000 }))
        .await;
    assert_eq!(set["downloadLimit"], 1_000);
    let kept = peer.ok("job.update", json!({ "id": id, "name": "a.bin" })).await;
    assert_eq!(kept["downloadLimit"], 1_000, "absent keeps it");
    let fetched = peer.ok("job.get", json!({ "id": id })).await;
    assert_eq!(fetched["downloadLimit"], 1_000);

    let cleared = peer
        .ok("job.update", json!({ "id": id, "downloadLimit": null }))
        .await;
    assert!(cleared.get("downloadLimit").is_none(), "null removes it");
}

#[tokio::test(start_paused = true)]
async fn a_limit_out_of_range_is_refused_where_it_is_and_adds_nothing() {
    let mut peer = held().await;
    let calls = [
        (
            json!({ "inputs": [URL], "options": { "downloadLimit": 999 } }),
            "options.downloadLimit",
        ),
        (
            json!({ "inputs": [URL, { "input": OTHER, "options": { "downloadLimit": 100_000_000_001_u64 } }] }),
            "inputs[1].options.downloadLimit",
        ),
    ];

    for (params, path) in calls {
        let error = peer.call("job.add", params).await.error.expect("refused");
        assert_eq!(error.code, 1104);
        assert_eq!(error.data, out_of_range(path));
        assert_eq!(
            error.message,
            "a speed limit must be from 1KB to 100GB per second"
        );
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));

    let added = peer.ok("job.add", json!({ "inputs": [URL] })).await;
    let id = added["jobs"][0]["id"].clone();
    let update = json!({ "id": id, "downloadLimit": 0, "name": "renamed.bin" });
    let error = peer.call("job.update", update).await.error.expect("refused");
    assert_eq!(error.data, out_of_range("downloadLimit"));
    let fetched = peer.ok("job.get", json!({ "id": id })).await;
    assert_eq!(fetched["name"], added["jobs"][0]["name"], "nothing changed");
}
