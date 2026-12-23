mod support;

use bw_core::api::ErrorKind;
use serde_json::{Value, json};
use support::{HANGING, Peer, URL};

fn error_kind(response: &bw_core::api::Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

async fn add(peer: &mut Peer, input: &str, queue: Option<&Value>) -> Value {
    let params = json!({ "inputs": [input], "options": { "queue": queue }, "onDuplicate": "add" });
    peer.ok("job.add", params).await["jobs"][0]["id"].clone()
}

/// Adds a job that ends in `state`.
async fn settled(peer: &mut Peer, input: &str, state: &str) -> Value {
    let id = add(peer, input, None).await;
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == state {
            return id;
        }
    }
}

async fn subscribed() -> Peer {
    let mut peer = Peer::ready().await;
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    peer
}

fn ids(result: &Value) -> Vec<Value> {
    let jobs = result["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| job["id"].clone()).collect()
}

#[tokio::test(start_paused = true)]
async fn finished_jobs_are_cleared_and_the_rest_stay() {
    let mut peer = subscribed().await;
    peer.serve(URL, b"twelve bytes");
    let finished = settled(&mut peer, URL, "complete").await;
    let running = add(&mut peer, HANGING, None).await;

    let removed = peer
        .ok("job.remove", json!({ "filter": { "state": "complete" } }))
        .await;

    assert_eq!(removed["removed"], json!([finished]));
    assert_eq!(ids(&peer.ok("job.list", json!({})).await), [running]);
}

#[tokio::test(start_paused = true)]
async fn a_queue_filter_passes_over_jobs_the_command_does_not_fit() {
    let mut peer = subscribed().await;
    peer.serve(URL, b"twelve bytes");
    settled(&mut peer, URL, "complete").await;
    let running = add(&mut peer, HANGING, None).await;
    let other = peer
        .ok("queue.create", json!({ "name": "Other", "maxActive": 2 }))
        .await;
    add(&mut peer, HANGING, Some(&other["id"])).await;
    let queues = peer.ok("queue.list", json!({})).await;
    let default = &queues["queues"][0]["id"];

    let paused = peer
        .ok("job.pause", json!({ "filter": { "queue": default } }))
        .await;

    assert_eq!(ids(&paused), [running]);
}

#[tokio::test(start_paused = true)]
async fn state_and_queue_must_both_match() {
    let mut peer = Peer::ready().await;
    let first = add(&mut peer, HANGING, None).await;
    let other = peer
        .ok("queue.create", json!({ "name": "Other", "maxActive": 2 }))
        .await;
    let second = add(&mut peer, HANGING, Some(&other["id"])).await;
    peer.ok("job.pause", json!({ "ids": [first, second] })).await;
    let filter = json!({ "state": "paused", "queue": other["id"] });

    let resumed = peer.ok("job.resume", json!({ "filter": filter })).await;

    assert_eq!(ids(&resumed), [second]);
}

#[tokio::test(start_paused = true)]
async fn failed_jobs_are_retried_and_moved_by_filter() {
    let mut peer = subscribed().await;
    let failed = settled(&mut peer, URL, "failed").await;
    let other = peer
        .ok("queue.create", json!({ "name": "Other", "maxActive": 2 }))
        .await;
    let filter = json!({ "state": "failed" });

    let moved = peer
        .ok("job.move", json!({ "filter": filter, "queue": other["id"] }))
        .await;
    let retried = peer.ok("job.retry", json!({ "filter": filter })).await;

    assert_eq!(moved["jobs"][0]["queue"], other["id"]);
    assert_eq!(ids(&retried), [failed]);
}

#[tokio::test(start_paused = true)]
async fn a_selection_that_could_surprise_changes_nothing() {
    let mut peer = Peer::ready().await;
    let id = add(&mut peer, HANGING, None).await;
    let missing_queue = "01J00000000000000000000000";
    let refusals = [
        (json!({}), ErrorKind::InvalidParams),
        (json!({ "filter": {} }), ErrorKind::InvalidParams),
        (
            json!({ "filter": { "tag": "old" }, "ids": null }),
            ErrorKind::InvalidParams,
        ),
        (
            json!({ "ids": [id], "filter": { "state": "complete" } }),
            ErrorKind::InvalidParams,
        ),
        (
            json!({ "filter": { "queue": missing_queue } }),
            ErrorKind::NotFound,
        ),
    ];

    for (params, kind) in refusals {
        let refused = peer.call("job.remove", params.clone()).await;
        assert_eq!(error_kind(&refused), Some(kind), "{params}");
    }
    assert_eq!(ids(&peer.ok("job.list", json!({})).await), [id]);
}
