//! `job.add`'s `options.start`: `paused` adds every job paused in the add's
//! own write, so its view, its `job.added`, and the job stay paused while
//! the queue starts the jobs added without it (ARCHITECTURE §9.2).

use crate::support::{Peer, URL};
use serde_json::{Value, json};

const OTHER: &str = "https://example.com/other.bin";

/// Every `job.state` and `job.added` until `id` reaches `state`, by method.
async fn until_state(peer: &mut Peer, id: &Value, state: &str) -> Vec<(String, Value)> {
    let mut heard = Vec::new();
    loop {
        let event = peer.notification().await;
        let params = event.params;
        let is_there = event.method == "job.state" && params["id"] == *id && params["job"]["state"] == state;
        heard.push((event.method, params));
        if is_there {
            return heard;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn an_add_with_start_paused_stores_its_jobs_paused_and_none_ever_starts() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"twelve bytes");
    peer.serve(OTHER, b"twelve bytes");
    peer.ok("events.subscribe", json!({ "kinds": ["job.state", "job.added"] }))
        .await;

    let paused = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL], "options": { "start": "paused" } }),
        )
        .await;
    let control = peer.ok("job.add", json!({ "inputs": [OTHER] })).await;
    let heard = until_state(&mut peer, &control["ids"][0], "complete").await;

    let id = &paused["ids"][0];
    assert_eq!(paused["jobs"][0]["state"], "paused");
    assert_eq!(paused["jobs"][0]["pausedReason"], "user");
    let of_paused: Vec<_> = heard
        .iter()
        .filter(|(_, params)| params["job"]["id"] == *id)
        .collect();
    assert_eq!(of_paused.len(), 1, "{of_paused:?}");
    assert_eq!(of_paused[0].0, "job.added");
    assert_eq!(of_paused[0].1["job"]["state"], "paused");
    assert_eq!(peer.ok("job.get", json!({ "id": id })).await["state"], "paused");
}

#[tokio::test(start_paused = true)]
async fn start_queued_is_the_default_and_a_start_of_no_kind_adds_nothing() {
    let mut peer = Peer::ready().await;

    let queued = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL], "options": { "start": "queued" } }),
        )
        .await;
    let refused = peer
        .call(
            "job.add",
            json!({ "inputs": [OTHER], "options": { "start": "later" } }),
        )
        .await;

    assert_ne!(queued["jobs"][0]["state"], "paused");
    assert!(refused.error.is_some());
    assert_eq!(peer.ok("job.counts", json!({})).await["all"], json!(1));
}

#[tokio::test(start_paused = true)]
async fn an_option_this_engine_does_not_know_is_refused_where_it_was_given() {
    let mut peer = Peer::ready().await;

    let error = peer
        .call(
            "job.add",
            json!({ "inputs": [URL], "options": { "startAt": 1_700_000_000 } }),
        )
        .await
        .error
        .expect("refused");

    assert_eq!(
        error.data,
        json!({ "kind": "invalid_params", "path": "options.startAt" })
    );
    assert_eq!(peer.ok("job.counts", json!({})).await["all"], json!(0));
}

/// Unknown fields inside nested options, where a parser other than the
/// schema's could take them: an internally tagged enum and an entry's own
/// options. Each is refused at its path.
#[tokio::test(start_paused = true)]
async fn an_unknown_field_inside_credentials_or_an_entrys_options_is_refused_where_it_is() {
    let mut peer = Peer::ready().await;
    let credentials = json!({ "scheme": "bearer", "token": "abc", "zz": 1 });
    let cases = [
        (
            json!({ "inputs": [URL], "options": { "credentials": credentials } }),
            "options.credentials.zz",
        ),
        (
            json!({ "inputs": [{ "input": URL, "options": { "zz": 1 } }] }),
            "inputs[0].options.zz",
        ),
    ];

    for (params, path) in cases {
        let error = peer.call("job.add", params).await.error.expect("refused");

        assert_eq!(error.data, json!({ "kind": "invalid_params", "path": path }));
    }
    assert_eq!(peer.ok("job.counts", json!({})).await["all"], json!(0));
}

/// A paused add that replaces an existing job stores the replacing job
/// paused: the one path where a record is made after a removal.
#[tokio::test(start_paused = true)]
async fn a_paused_add_that_replaces_a_job_stores_the_new_one_paused() {
    let mut peer = Peer::ready().await;
    let first = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL], "options": { "start": "paused" } }),
        )
        .await;
    peer.ok("job.resume", json!({ "ids": first["ids"] })).await;

    let replacing = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL], "onDuplicate": "replace", "options": { "start": "paused" } }),
        )
        .await;

    let id = &replacing["ids"][0];
    assert_ne!(id, &first["ids"][0]);
    assert_eq!(peer.ok("job.get", json!({ "id": id })).await["state"], "paused");
    assert_eq!(peer.ok("job.counts", json!({})).await["all"], json!(1));
}
