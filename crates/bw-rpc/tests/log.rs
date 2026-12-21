//! `job.get` with `include: ["log"]`: what a job's life records, in order,
//! with levels, without secrets, and a page at a time with `logAfter`.

mod support;

use bw_core::ports::VerifyPort;
use bw_testkit::fakes::{FNV1A_64, FnvVerifier};
use serde_json::{Value, json};
use support::{HANGING, MOVED, Peer, URL};

const BODY: &[u8] = b"twelve bytes";

/// Adds `entry` and waits, on a subscription opened here, until it is in `state`.
async fn added_until(peer: &mut Peer, entry: Value, state: &str) -> String {
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let added = peer.ok("job.add", json!({ "inputs": [entry] })).await;
    let id = added["jobs"][0]["id"].as_str().expect("id").to_owned();
    until_state(peer, &id, state).await;
    id
}

async fn until_state(peer: &mut Peer, id: &str, state: &str) {
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == state {
            return;
        }
    }
}

async fn log(peer: &mut Peer, params: Value) -> Value {
    let job = peer.ok("job.get", params).await;
    job["log"].clone()
}

fn kinds(log: &Value) -> Vec<&str> {
    let entries = log["entries"].as_array().expect("entries");
    entries
        .iter()
        .map(|entry| entry["kind"].as_str().expect("kind"))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_verified_download_logs_its_life_from_added_to_completed() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, BODY);
    let mut hasher = FnvVerifier::default().hasher(&FNV1A_64).await.expect("fnv");
    hasher.update(BODY);
    let checksum = format!("fnv1a64:{}", hasher.finish().to_hex());
    let entry = json!({ "input": URL, "checksum": checksum });
    let id = added_until(&mut peer, entry, "complete").await;

    let log = log(&mut peer, json!({ "id": id, "include": ["log"] })).await;

    let life = [
        "added",
        "started",
        "downloading",
        "verifying",
        "verified",
        "completed",
    ];
    assert_eq!(kinds(&log), life);
    assert_eq!(log["hasEarlier"], false);
    let entries = log["entries"].as_array().expect("entries");
    assert!(entries.iter().all(|entry| entry["level"] == "info"), "{log}");
    assert_eq!(entries[2]["totalBytes"], BODY.len());
    assert_eq!(entries[2]["hasRanges"], true);
    assert_eq!(entries[4]["algorithms"], json!(["fnv1a64"]));
}

#[tokio::test(start_paused = true)]
async fn a_failure_is_logged_as_an_error_with_its_kind() {
    let mut peer = Peer::ready().await;
    let id = added_until(&mut peer, json!(URL), "failed").await;

    let log = log(&mut peer, json!({ "id": id, "include": ["log"] })).await;

    assert_eq!(kinds(&log), ["added", "started", "failed"]);
    let failed = &log["entries"][2];
    assert_eq!(failed["level"], "error");
    assert_eq!(failed["error"], "http_status");
    assert_eq!(failed["message"], "404 not found");
}

#[tokio::test(start_paused = true)]
async fn a_redirect_is_logged_without_credentials_signature_or_fragment() {
    let mut peer = Peer::ready().await;
    peer.serve(MOVED, BODY);
    let id = added_until(&mut peer, json!(MOVED), "complete").await;

    let log = log(&mut peer, json!({ "id": id, "include": ["log"] })).await;

    let redirected = &log["entries"][2];
    assert_eq!(redirected["kind"], "redirected");
    assert_eq!(redirected["to"], "https://mirror.example.net/file.bin");
    let text = log.to_string();
    for secret in ["user", "hunter2", "s3cr3t", "part"] {
        assert!(!text.contains(secret), "{secret} reached the log: {text}");
    }
}

#[tokio::test(start_paused = true)]
async fn pausing_and_resuming_are_logged_and_paged_after_a_seq() {
    let mut peer = Peer::ready().await;
    let id = added_until(&mut peer, json!(HANGING), "starting").await;
    let first = log(&mut peer, json!({ "id": id, "include": ["log"] })).await;
    let seen = first["entries"][1]["seq"].clone();

    peer.ok("job.pause", json!({ "ids": [id] })).await;
    peer.ok("job.resume", json!({ "ids": [id] })).await;
    until_state(&mut peer, &id, "starting").await;

    let newer = log(
        &mut peer,
        json!({ "id": id, "include": ["log"], "logAfter": seen }),
    )
    .await;
    assert_eq!(kinds(&newer), ["paused", "resumed", "started"]);
    assert_eq!(newer["entries"][0]["reason"], "user");
    assert_eq!(newer["entries"][0]["level"], "info");
    assert_eq!(
        newer["hasEarlier"], false,
        "entries before the page are not dropped ones"
    );
    let plain = peer.ok("job.get", json!({ "id": id })).await;
    assert!(plain.get("log").is_none(), "the log came without being asked for");
}
