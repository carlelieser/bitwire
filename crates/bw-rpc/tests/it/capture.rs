//! The `capture.*` methods over the capture token (ARCHITECTURE §9.2).

use bw_core::api::{ErrorKind, Response};
use serde_json::{Value, json};

use crate::support::{CAPTURE_TOKEN, Peer, URL, hello};

const CHROME_ID: &str = "abcdefghijklmnopabcdefghijklmnop";
const OTHER_URL: &str = "https://example.com/other.bin";

fn kind(response: &Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

async fn capture_peer() -> Peer {
    let mut peer = Peer::start().await;
    let response = peer.call("api.hello", hello(CAPTURE_TOKEN, &[1])).await;
    assert_eq!(response.error, None, "the hello was refused");
    peer
}

async fn capture_add(peer: &mut Peer, url: &str) -> Value {
    peer.ok(
        "job.add",
        json!({ "inputs": [url], "options": { "start": "paused" } }),
    )
    .await
}

#[tokio::test(start_paused = true)]
async fn a_browser_connection_is_noted_and_read_back() {
    let mut peer = capture_peer().await;

    peer.ok(
        "capture.connect",
        json!({ "browser": "chrome", "extensionId": CHROME_ID }),
    )
    .await;

    let listed = peer.ok("capture.listConnected", Value::Null).await;

    let connected = listed["connected"].as_array().expect("connections");
    assert_eq!(connected.len(), 1);
    assert_eq!(connected[0]["browser"], "chrome");
    assert_eq!(connected[0]["extensionId"], CHROME_ID);
    assert!(connected[0]["lastAt"].is_number());
}

#[tokio::test(start_paused = true)]
async fn a_browser_the_engine_does_not_name_counts_as_other() {
    let mut peer = capture_peer().await;

    peer.ok(
        "capture.connect",
        json!({ "browser": "netscape", "extensionId": CHROME_ID }),
    )
    .await;

    let listed = peer.ok("capture.listConnected", Value::Null).await;

    assert_eq!(listed["connected"][0]["browser"], "other");
}

#[tokio::test(start_paused = true)]
async fn an_extension_id_that_is_not_one_is_refused() {
    let mut peer = capture_peer().await;

    let refused = peer
        .call(
            "capture.connect",
            json!({ "browser": "chrome", "extensionId": "no" }),
        )
        .await;

    assert_eq!(kind(&refused), Some(ErrorKind::InvalidInput));
    let listed = peer.ok("capture.listConnected", Value::Null).await;
    assert_eq!(listed["connected"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_capture_add_is_listed_recent_newest_first() {
    let mut peer = capture_peer().await;
    let first = capture_add(&mut peer, URL).await;
    let second = capture_add(&mut peer, OTHER_URL).await;

    let listed = peer.ok("capture.listRecent", json!({ "limit": 5 })).await;

    let jobs = listed["jobs"].as_array().expect("jobs");
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0]["id"], second["ids"][0]);
    assert_eq!(jobs[1]["id"], first["ids"][0]);
    assert_eq!(jobs[0]["name"], "other.bin");
    assert_eq!(jobs[0]["state"], "paused");
    assert_eq!(jobs[0]["completedBytes"], 0);
}

#[tokio::test(start_paused = true)]
async fn list_recent_takes_its_limit_from_the_call() {
    let mut peer = capture_peer().await;
    for url in [URL, OTHER_URL, "https://example.com/third.bin"] {
        capture_add(&mut peer, url).await;
    }

    let one = peer.ok("capture.listRecent", json!({ "limit": 1 })).await;
    let none = peer.ok("capture.listRecent", json!({ "limit": 0 })).await;
    let all = peer.ok("capture.listRecent", json!({})).await;
    let refused = peer.call("capture.listRecent", json!({ "limit": 51 })).await;

    assert_eq!(one["jobs"].as_array().expect("jobs").len(), 1);
    assert_eq!(none["jobs"], json!([]));
    assert_eq!(all["jobs"].as_array().expect("jobs").len(), 3);
    assert_eq!(kind(&refused), Some(ErrorKind::InvalidParams));
}

#[tokio::test(start_paused = true)]
async fn the_capture_settings_read_the_defaults_and_take_a_site_rule() {
    let mut peer = capture_peer().await;

    let defaults = peer.ok("capture.getSettings", Value::Null).await;

    assert_eq!(defaults["minSize"], "1MiB");
    assert_eq!(defaults["siteRules"], json!([]));
    assert_eq!(defaults["dialog"], "when_needed");

    let set = peer
        .ok(
            "capture.setSiteRule",
            json!({ "site": "example.com", "rule": "never" }),
        )
        .await;

    assert_eq!(
        set["siteRules"],
        json!([{ "site": "example.com", "rule": "never" }])
    );

    let removed = peer
        .ok(
            "capture.setSiteRule",
            json!({ "site": "example.com", "rule": "default" }),
        )
        .await;

    assert_eq!(removed["siteRules"], json!([]));
}
