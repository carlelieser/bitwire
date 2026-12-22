//! `job.add` entries with options of their own: each replaces the shared
//! option of the same name for its job alone, a refused one adds nothing
//! and names where it is, shared secrets never reach a second origin, and
//! an entry left out as a duplicate is named as not applied.

mod support;

use serde_json::{Value, json};
use support::{Peer, URL};

const BODY: &[u8] = b"twelve bytes";
const SAME_SITE: &str = "https://example.com/other.bin";
/// The same host on another port: another origin.
const OTHER_SITE: &str = "https://example.com:8443/file.bin";

/// A peer whose default queue is paused, so jobs stay as they were added.
async fn held() -> Peer {
    let mut peer = Peer::ready().await;
    for url in [URL, SAME_SITE, OTHER_SITE] {
        peer.serve(url, BODY);
    }
    let queue = peer.ok("queue.list", json!({})).await["queues"][0]["id"].clone();
    peer.ok("queue.pause", json!({ "id": queue })).await;
    peer
}

async fn request_view(peer: &mut Peer, id: &Value) -> Value {
    let fetched = peer
        .ok("job.get", json!({ "id": id, "include": ["request"] }))
        .await;
    json!({ "request": fetched["request"], "maxConnections": fetched["maxConnections"] })
}

fn shared() -> Value {
    json!({
        "headers": [{ "name": "X-Shared", "value": "s3cret" }],
        "userAgent": "Shared/1",
        "maxConnections": 2,
    })
}

#[tokio::test(start_paused = true)]
async fn each_entry_replaces_only_the_shared_options_it_names() {
    let mut peer = held().await;
    let inputs = json!([
        URL,
        { "input": OTHER_SITE, "options": { "headers": [], "cookies": "b=1" } },
        { "input": SAME_SITE, "options": { "userAgent": null, "maxConnections": 4 } },
    ]);

    let added = peer
        .ok("job.add", json!({ "inputs": inputs, "options": shared() }))
        .await;

    let ids: Vec<Value> = (0..3).map(|index| added["jobs"][index]["id"].clone()).collect();
    let expected = [
        json!({ "request": { "userAgent": "Shared/1", "headerNames": ["X-Shared"] }, "maxConnections": 2 }),
        json!({
            "request": { "userAgent": "Shared/1", "cookies": { "count": 1, "names": ["b"] } },
            "maxConnections": 2,
        }),
        json!({ "request": { "headerNames": ["X-Shared"] }, "maxConnections": 4 }),
    ];
    for (id, expected) in ids.iter().zip(expected) {
        assert_eq!(request_view(&mut peer, id).await, expected);
    }
}

#[tokio::test(start_paused = true)]
async fn one_refused_entry_adds_nothing_and_names_where_it_is() {
    let mut peer = held().await;
    let bad = json!({ "headers": [{ "name": "X-Token", "value": "t0ken\n" }] });
    let refusals = [
        (bad, "inputs[1].options.headers[0].value", "headers"),
        (
            json!({ "maxConnections": 33 }),
            "inputs[1].options.maxConnections",
            "maxConnections",
        ),
        (
            json!({ "referrer": "ftp://example.com/" }),
            "inputs[1].options.referrer",
            "referrer",
        ),
    ];

    for (own, path, field) in refusals {
        let inputs = json!([{ "input": URL, "options": { "cookies": "a=1" } }, { "input": SAME_SITE, "options": own }]);
        let error = peer
            .call("job.add", json!({ "inputs": inputs }))
            .await
            .error
            .expect("refused");

        assert_eq!(error.code, 1104);
        assert_eq!(
            error.data,
            json!({ "kind": "invalid_input", "field": field, "path": path })
        );
        assert!(!error.message.contains("t0ken"), "{}", error.message);
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
    assert_eq!(peer.credentials.names(), Vec::<String>::new(), "no key was made");
}

#[tokio::test(start_paused = true)]
async fn a_malformed_entry_is_refused_by_its_path() {
    let mut peer = held().await;
    let inputs = json!([URL, { "input": SAME_SITE, "options": { "cookies": ["a=1"] } }]);

    let error = peer
        .call("job.add", json!({ "inputs": inputs }))
        .await
        .error
        .expect("refused");

    assert_eq!(error.code, -32602);
    assert_eq!(error.message, "`inputs[1].options.cookies` is not valid");
}

#[tokio::test(start_paused = true)]
async fn shared_secrets_reach_one_origin_only() {
    let mut peer = held().await;
    let cookies = json!({ "cookies": "bank=s3cret" });
    let spanning = json!({ "inputs": [URL, OTHER_SITE], "options": cookies });

    let error = peer.call("job.add", spanning).await.error.expect("refused");

    let data = json!({ "kind": "invalid_input", "field": "cookies", "path": "options.cookies" });
    assert_eq!(error.data, data);
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
    assert_eq!(peer.credentials.names(), Vec::<String>::new(), "no key was made");
    for own in [json!(null), json!("evil=own")] {
        let replaced = json!([URL, SAME_SITE, { "input": OTHER_SITE, "options": { "cookies": own } }]);
        let added = peer
            .ok(
                "job.add",
                json!({ "inputs": replaced, "options": cookies, "onDuplicate": "add" }),
            )
            .await;
        let other = request_view(&mut peer, &added["jobs"][2]["id"]).await;
        let names = other["request"]["cookies"]["names"].clone();
        assert_ne!(
            names,
            json!(["bank"]),
            "the other site never gets the shared cookies"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_skipped_entry_with_its_own_options_is_named_as_not_applied() {
    let mut peer = held().await;
    peer.ok("job.add", json!({ "inputs": [SAME_SITE] })).await;
    let inputs = json!([
        { "input": URL, "options": { "cookies": "a=1" } },
        { "input": SAME_SITE, "options": { "cookies": "b=1" } },
        SAME_SITE,
    ]);

    let added = peer
        .ok("job.add", json!({ "inputs": inputs, "onDuplicate": "skip" }))
        .await;

    assert_eq!(added["jobs"].as_array().map(Vec::len), Some(1));
    assert_eq!(added["requestOptionsNotApplied"], json!([1]));
}
