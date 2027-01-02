//! The bounds are set small to reach them with few jobs; the engine's own are checked by arithmetic.

use bw_core::api::add::MAX_ADD_ROWS;
use bw_core::api::listing::{Listing, MAX_LISTED, MAX_LISTED_BYTES, encoded_len};
use bw_core::api::{ErrorKind, MAX_FRAME_LEN};
use bw_rpc::Bounds;
use bw_testkit::fakes::MemoryStorage;
use serde_json::{Value, json};

use crate::support::{Peer, Setup};

fn links(count: usize) -> Vec<String> {
    (0..count)
        .map(|index| format!("https://example.com/file-{index}.bin"))
        .collect()
}

async fn bounded(bounds: Bounds) -> Peer {
    Peer::ready_in(
        MemoryStorage::default(),
        Setup {
            bounds,
            ..Setup::default()
        },
    )
    .await
}

fn listing(max_entries: usize, max_bytes: usize) -> Bounds {
    Bounds {
        listing: Listing {
            max_entries,
            max_bytes,
            ..Listing::default()
        },
        ..Bounds::default()
    }
}

async fn held_queue(peer: &mut Peer) -> Value {
    let held = peer
        .ok("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    peer.ok("queue.pause", json!({ "id": held["id"] })).await;
    held["id"].clone()
}

async fn add_held(peer: &mut Peer, count: usize) -> Value {
    let queue = held_queue(peer).await;
    peer.ok(
        "job.add",
        json!({ "inputs": links(count), "options": { "queue": queue } }),
    )
    .await
}

async fn job_count(peer: &mut Peer) -> Value {
    peer.ok("job.counts", json!({})).await["all"].clone()
}

#[tokio::test(start_paused = true)]
async fn an_add_lists_the_first_views_and_gives_every_id_in_order() {
    let mut peer = bounded(listing(3, MAX_LISTED_BYTES)).await;

    let added = add_held(&mut peer, 8).await;

    assert_eq!(added["addedCount"], json!(8));
    let ids = added["ids"].as_array().expect("ids");
    assert_eq!(ids.len(), 8);
    let listed: Vec<(Value, Value)> = added["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| (job["id"].clone(), job["input"].clone()))
        .collect();
    let first: Vec<(Value, Value)> = ids
        .iter()
        .zip(links(8))
        .take(3)
        .map(|(id, link)| (id.clone(), json!(link)))
        .collect();
    assert_eq!(listed, first);
    assert_eq!(job_count(&mut peer).await, json!(8));
}

#[tokio::test(start_paused = true)]
async fn a_skipped_duplicate_gives_its_id_in_skipped_ids() {
    let mut peer = Peer::ready().await;
    let queue = held_queue(&mut peer).await;
    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": links(2), "options": { "queue": queue } }),
        )
        .await;

    let skipped = peer
        .ok(
            "job.add",
            json!({ "inputs": links(2), "options": { "queue": queue }, "onDuplicate": "skip" }),
        )
        .await;

    assert_eq!(skipped["skippedCount"], json!(2));
    assert_eq!(skipped["skippedIds"], added["ids"]);
}

#[tokio::test(start_paused = true)]
async fn views_stop_before_the_one_that_would_pass_the_listed_bytes() {
    let max_bytes = 900;
    let mut peer = bounded(listing(MAX_LISTED, max_bytes)).await;

    let added = add_held(&mut peer, 6).await;

    let jobs = added["jobs"].as_array().expect("jobs");
    assert!(!jobs.is_empty() && jobs.len() < 6, "{} views listed", jobs.len());
    assert!(
        encoded_len(jobs) <= max_bytes,
        "{} bytes of views",
        encoded_len(jobs)
    );
    let next = peer
        .ok("job.get", json!({ "id": added["ids"][jobs.len()] }))
        .await;
    let mut one_more = jobs.clone();
    one_more.push(next);
    assert!(encoded_len(&one_more) > max_bytes);
    assert_eq!(added["ids"].as_array().map(Vec::len), Some(6));
    assert_eq!(added["addedCount"], json!(6));
}

#[tokio::test(start_paused = true)]
async fn pausing_by_an_adds_ids_pauses_every_job_past_the_listed_views() {
    let mut peer = bounded(listing(3, MAX_LISTED_BYTES)).await;
    let queue = held_queue(&mut peer).await;
    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": links(8), "options": { "queue": queue } }),
        )
        .await;

    peer.ok("job.pause", json!({ "ids": added["ids"] })).await;
    peer.ok("queue.resume", json!({ "id": queue })).await;

    let counts = peer.ok("job.counts", json!({})).await;
    assert_eq!(added["jobs"].as_array().map(Vec::len), Some(3));
    assert_eq!(counts["states"], json!([{ "state": "paused", "count": 8 }]));
}

#[tokio::test(start_paused = true)]
async fn more_inputs_than_a_call_takes_are_refused_and_add_nothing() {
    let mut peer = Peer::ready().await;
    let inputs = vec![""; MAX_ADD_ROWS + 1];

    let refused = peer.call("job.add", json!({ "inputs": inputs })).await;

    let error = refused.error.expect("refused");
    assert_eq!(error.code, ErrorKind::InvalidParams.code());
    assert_eq!(error.data["maxRows"], json!(MAX_ADD_ROWS));
    assert_eq!(job_count(&mut peer).await, json!(0));
}

#[tokio::test(start_paused = true)]
async fn a_reply_too_large_for_a_message_is_an_error_and_the_connection_stays() {
    let max_message_bytes = 2_048;
    let mut peer = bounded(Bounds {
        max_message_bytes,
        ..listing(12, MAX_LISTED_BYTES)
    })
    .await;
    // One at a time, so each add's reply holds one view.
    let queue = held_queue(&mut peer).await;
    for link in links(12) {
        let one = json!({ "inputs": [link], "options": { "queue": queue } });
        peer.ok("job.add", one).await;
    }

    // A page of twelve views, which the listing allows, is more than the
    // message holds.
    let listed = peer.call("job.list", json!({ "limit": 12 })).await;

    let error = listed.error.expect("too large to send");
    assert_eq!(error.code, ErrorKind::Internal.code());
    assert_eq!(error.data["reason"], "reply_too_large");
    assert_eq!(error.data["size"]["maxBytes"], json!(max_message_bytes));
    assert!(error.data["size"]["bytes"].as_u64() > Some(2_048));
    assert_eq!(job_count(&mut peer).await, json!(12));
}

const LISTED_ID_BYTES: usize = "\"01JZ0000000000000000000000\",".len();
/// `requestOptionsNotApplied` and `notAdded` at their longest: a five-digit index and a `file_exists` reason.
const INDICES_BYTES: usize =
    MAX_ADD_ROWS * ("12345,".len() + "{\"index\":12345,\"reason\":\"file_exists\"},".len());
/// Counts, field names, and the response around the result.
const ENVELOPE_BYTES: usize = 4 * 1024;

#[test]
fn the_engines_bounds_keep_the_largest_add_result_within_a_message() {
    assert_eq!(
        Bounds::default(),
        Bounds {
            max_add_rows: MAX_ADD_ROWS,
            listing: Listing {
                max_entries: MAX_LISTED,
                max_bytes: MAX_LISTED_BYTES,
                ..Listing::default()
            },
            max_message_bytes: MAX_FRAME_LEN,
            outbound_messages: bw_rpc::OUTBOUND_BUFFER,
        }
    );
    let views = 2 * MAX_LISTED_BYTES;
    let largest = views + MAX_ADD_ROWS * LISTED_ID_BYTES + INDICES_BYTES + ENVELOPE_BYTES;
    assert!(largest < MAX_FRAME_LEN, "{largest} bytes");
}
