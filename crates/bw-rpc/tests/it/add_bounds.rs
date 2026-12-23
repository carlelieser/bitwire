//! `job.add`'s bounds: how many inputs one call takes, and an answer that
//! fits one message however many jobs it added or how long their links
//! are; and a reply too large for a message answered with an error.

use bw_core::api::ErrorKind;
use bw_core::api::add::MAX_ADD_ROWS;
use bw_core::api::listing::{MAX_LISTED as MAX_ADD_LISTED, MAX_LISTED_BYTES as MAX_ADD_LISTED_BYTES};
use serde_json::{Value, json};

use crate::support::Peer;

/// A link of `len` bytes, its padding in the query so its name stays short.
fn link(index: usize, len: usize) -> String {
    let base = format!("https://example.com/file-{index}.bin?sig=");
    let pad = "s".repeat(len.saturating_sub(base.len()));
    format!("{base}{pad}")
}

fn links(count: usize, len: usize) -> Vec<String> {
    (0..count).map(|index| link(index, len)).collect()
}

/// A queue that starts nothing, so the jobs added to it stay as they are.
async fn held_queue(peer: &mut Peer) -> Value {
    let held = peer
        .ok("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    peer.ok("queue.pause", json!({ "id": held["id"] })).await;
    held["id"].clone()
}

async fn job_count(peer: &mut Peer) -> Value {
    peer.ok("job.counts", json!({})).await["all"].clone()
}

#[tokio::test(start_paused = true)]
async fn ten_thousand_long_links_are_added_with_an_answer_that_fits() {
    let mut peer = Peer::ready().await;
    let queue = held_queue(&mut peer).await;
    let inputs = links(MAX_ADD_ROWS, 1_500);

    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": inputs, "options": { "queue": queue } }),
        )
        .await;

    assert_eq!(added["addedCount"], json!(MAX_ADD_ROWS));
    let ids = added["ids"].as_array().expect("ids");
    assert_eq!(ids.len(), MAX_ADD_ROWS);
    let jobs = added["jobs"].as_array().expect("jobs");
    assert_eq!(jobs.len(), MAX_ADD_LISTED);
    let listed: Vec<&Value> = jobs.iter().map(|job| &job["id"]).collect();
    assert_eq!(listed, ids.iter().take(MAX_ADD_LISTED).collect::<Vec<_>>());
    assert_eq!(job_count(&mut peer).await, json!(MAX_ADD_ROWS));
}

#[tokio::test(start_paused = true)]
async fn more_inputs_than_a_call_takes_are_refused_and_add_nothing() {
    let mut peer = Peer::ready().await;
    let inputs = links(MAX_ADD_ROWS + 1, 0);

    let refused = peer.call("job.add", json!({ "inputs": inputs })).await;

    let error = refused.error.expect("refused");
    assert_eq!(error.code, ErrorKind::InvalidParams.code());
    assert_eq!(error.data["maxRows"], json!(MAX_ADD_ROWS));
    assert_eq!(job_count(&mut peer).await, json!(0));
}

#[tokio::test(start_paused = true)]
async fn views_of_very_long_links_stop_at_the_listed_bytes_and_every_id_is_given() {
    let mut peer = Peer::ready().await;
    let queue = held_queue(&mut peer).await;
    let inputs = links(300, 27_000);

    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": inputs, "options": { "queue": queue } }),
        )
        .await;

    let jobs = added["jobs"].as_array().expect("jobs");
    assert!(
        !jobs.is_empty() && jobs.len() < 300,
        "{} views listed",
        jobs.len()
    );
    let bytes = serde_json::to_vec(jobs).expect("views").len();
    assert!(bytes <= MAX_ADD_LISTED_BYTES, "{bytes} bytes of views");
    assert_eq!(added["ids"].as_array().map(Vec::len), Some(300));
    assert_eq!(added["addedCount"], json!(300));
}

#[tokio::test(start_paused = true)]
async fn a_reply_too_large_for_a_message_is_an_error_and_the_connection_stays() {
    let mut peer = Peer::ready().await;
    let queue = held_queue(&mut peer).await;
    for half in 0..2 {
        let inputs: Vec<String> = (0..500).map(|index| link(half * 500 + index, 17_000)).collect();
        peer.ok(
            "job.add",
            json!({ "inputs": inputs, "options": { "queue": queue } }),
        )
        .await;
    }

    let listed = peer.call("job.list", json!({ "limit": 1_000 })).await;

    let error = listed.error.expect("too large to send");
    assert_eq!(error.code, ErrorKind::Internal.code());
    assert_eq!(job_count(&mut peer).await, json!(1_000));
}
