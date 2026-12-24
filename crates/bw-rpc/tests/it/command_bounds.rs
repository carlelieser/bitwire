//! What a command that changes many jobs answers (ARCHITECTURE §9.2
//! "Listing"): the first views as the listing rule lists them, how many
//! jobs it changed, and their ids up to the ids' bound. The bounds are set
//! small, so each is reached with a few jobs; the engine's own are checked
//! by counting.

use std::collections::HashSet;

use bw_core::api::MAX_FRAME_LEN;
use bw_core::api::listing::{Listing, MAX_LISTED, MAX_LISTED_BYTES, MAX_LISTED_IDS, encoded_len};
use bw_core::ids::JobId;
use bw_rpc::Bounds;
use bw_testkit::fakes::MemoryStorage;
use serde_json::{Value, json};

use crate::support::{Peer, Setup};

fn links(count: usize) -> Vec<String> {
    (0..count)
        .map(|index| format!("https://example.com/file-{index}.bin"))
        .collect()
}

/// A peer whose results list at most `max_entries` views and `max_ids` ids.
async fn bounded(max_entries: usize, max_ids: usize) -> Peer {
    let listing = Listing {
        max_entries,
        max_ids,
        ..Listing::default()
    };
    let setup = Setup {
        bounds: Bounds {
            listing,
            ..Bounds::default()
        },
        ..Setup::default()
    };
    Peer::ready_in(MemoryStorage::default(), setup).await
}

/// The ids of `count` jobs added to a queue that starts none of them.
async fn add_held(peer: &mut Peer, count: usize) -> Vec<Value> {
    let held = peer
        .ok("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    peer.ok("queue.pause", json!({ "id": held["id"] })).await;
    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": links(count), "options": { "queue": held["id"] } }),
        )
        .await;
    added["ids"].as_array().expect("ids").clone()
}

/// `result` lists the views of the first `views` of `changed`, counts them
/// all, and gives the ids of the first `ids`, in the order they changed.
fn assert_listed(result: &Value, changed: &[Value], views: usize, ids: usize) {
    let listed: Vec<&Value> = result["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| &job["id"])
        .collect();
    let given = result["ids"].as_array().expect("ids");
    assert_eq!(result["changedCount"], json!(changed.len()));
    assert_eq!(given.as_slice(), &changed[..ids]);
    assert_eq!(listed, changed[..views].iter().collect::<Vec<_>>());
}

/// Whether every id `result` gives is one of `ids`.
fn is_among(result: &Value, ids: &[Value]) -> bool {
    let known: HashSet<&Value> = ids.iter().collect();
    result["ids"]
        .as_array()
        .expect("ids")
        .iter()
        .all(|id| known.contains(id))
}

#[tokio::test(start_paused = true)]
async fn a_pause_resume_and_move_list_the_first_views_and_count_every_job() {
    let mut peer = bounded(2, 3).await;
    let ids = add_held(&mut peer, 5).await;

    let paused = peer.ok("job.pause", json!({ "ids": ids })).await;
    let resumed = peer.ok("job.resume", json!({ "ids": ids })).await;
    let moved = peer.ok("job.move", json!({ "ids": ids, "to": "top" })).await;

    assert_listed(&paused, &ids, 2, 3);
    assert_listed(&resumed, &ids, 2, 3);
    let order = moved["ids"].as_array().expect("ids");
    assert_eq!(moved["changedCount"], json!(5));
    assert_eq!(order.len(), 3);
    assert_eq!(moved["jobs"].as_array().map(Vec::len), Some(2));
    assert_eq!(moved["jobs"][1]["id"], order[1]);
}

#[tokio::test(start_paused = true)]
async fn pausing_and_resuming_every_job_lists_the_first_and_counts_them_all() {
    let mut peer = bounded(1, 4).await;
    let ids = add_held(&mut peer, 6).await;

    let paused = peer.ok("engine.pauseAll", json!(null)).await;
    let resumed = peer.ok("engine.resumeAll", json!(null)).await;

    for result in [&paused, &resumed] {
        assert_eq!(result["changedCount"], json!(6));
        assert_eq!(result["jobs"].as_array().map(Vec::len), Some(1));
        assert_eq!(result["ids"].as_array().map(Vec::len), Some(4));
        assert_eq!(result["jobs"][0]["id"], result["ids"][0]);
        assert!(is_among(result, &ids), "{result}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_restore_lists_the_first_views_and_brings_back_every_job() {
    let mut peer = bounded(2, 3).await;
    let ids = add_held(&mut peer, 5).await;
    let removed = peer
        .ok("job.remove", json!({ "ids": ids, "deleteData": false }))
        .await;

    let restored = peer.ok("job.restore", json!({ "undo": removed["undo"] })).await;

    let listed: Vec<&Value> = restored["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .map(|job| &job["id"])
        .collect();
    assert_eq!(listed, ids[..2].iter().collect::<Vec<_>>());
    assert_eq!(restored["ids"], json!(ids[..3]));
    assert_eq!(restored["restoredCount"], json!(5));
    assert_eq!(restored["filesNotRestoredCount"], json!(0));
    assert_eq!(peer.ok("job.counts", json!({})).await["all"], json!(5));
}

/// A peer over a Trash that gives nothing back, so no file of a removal
/// comes back, with `listing` as its rule, and the ids of three finished
/// jobs whose removal moved their files to it.
async fn removed_without_files(listing: Listing) -> (Peer, Vec<Value>, Value) {
    let setup = Setup {
        bounds: Bounds {
            listing,
            ..Bounds::default()
        },
        ..Setup::default()
    };
    let storage = MemoryStorage::default().with_final_trash();
    let mut peer = Peer::ready_in(storage, setup).await;
    let urls = links(3);
    for url in &urls {
        peer.serve(url, b"twelve bytes");
    }
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    // The result of an add lists only so many jobs, so the ids are read
    // from the jobs as they complete, in the order they will be removed.
    peer.ok("job.add", json!({ "inputs": urls })).await;
    let mut ids: Vec<Value> = Vec::new();
    while ids.len() < 3 {
        let event = peer.notification_named("job.state").await;
        if event["job"]["state"] == "complete" && !ids.contains(&event["id"]) {
            ids.push(event["id"].clone());
        }
    }
    let removed = peer
        .ok("job.remove", json!({ "ids": ids, "deleteData": true }))
        .await;
    (peer, ids, removed["undo"].clone())
}

#[tokio::test(start_paused = true)]
async fn files_not_restored_list_the_first_entries_and_count_them_all() {
    let listing = Listing {
        max_entries: 2,
        ..Listing::default()
    };
    let (mut peer, ids, undo) = removed_without_files(listing).await;

    let restored = peer.ok("job.restore", json!({ "undo": undo })).await;

    assert_eq!(restored["filesNotRestoredCount"], json!(3));
    assert_eq!(restored["filesNotRestored"], json!(ids[..2]));
    assert_eq!(restored["restoredCount"], json!(3));
}

#[tokio::test(start_paused = true)]
async fn files_not_restored_stop_before_the_one_that_would_pass_the_listed_bytes() {
    // `[id,id]`: two brackets and a comma, and each id with its quotes.
    let id_bytes = JobId::from_parts(0, 0).to_string().len() + 2;
    let listing = Listing {
        max_bytes: 2 * id_bytes + 3,
        ..Listing::default()
    };
    let (mut peer, ids, undo) = removed_without_files(listing).await;

    let restored = peer.ok("job.restore", json!({ "undo": undo })).await;

    assert_eq!(restored["filesNotRestoredCount"], json!(3));
    assert_eq!(restored["filesNotRestored"], json!(ids[..2]));
}

/// How many bytes the view of a paused job of [`add_held`] takes.
async fn paused_view_bytes() -> usize {
    let mut peer = Peer::ready().await;
    let ids = add_held(&mut peer, 1).await;
    let paused = peer.ok("job.pause", json!({ "ids": ids })).await;
    encoded_len(&paused["jobs"][0])
}

#[tokio::test(start_paused = true)]
async fn views_stop_before_the_one_that_would_pass_the_listed_bytes() {
    // `[view,view]`: two brackets and a comma.
    let max_bytes = 2 * paused_view_bytes().await + 3;
    let listing = Listing {
        max_bytes,
        ..Listing::default()
    };
    let setup = Setup {
        bounds: Bounds {
            listing,
            ..Bounds::default()
        },
        ..Setup::default()
    };
    let mut peer = Peer::ready_in(MemoryStorage::default(), setup).await;
    let ids = add_held(&mut peer, 4).await;

    let paused = peer.ok("job.pause", json!({ "ids": ids })).await;

    let jobs = paused["jobs"].as_array().expect("jobs");
    assert!(encoded_len(jobs) <= max_bytes, "{} bytes", encoded_len(jobs));
    assert_listed(&paused, &ids, 2, 4);
}

/// The longest id a result gives, with its quotes and the comma after it.
const LISTED_ID_BYTES: usize = 2 + 26 + 1;
/// The count, the field names, and the response around the result.
const ENVELOPE_BYTES: usize = 4 * 1024;

#[test]
fn the_largest_command_result_fits_a_message() {
    assert_eq!(JobId::from_parts(0, 0).to_string().len() + 3, LISTED_ID_BYTES);
    let listing = Listing::default();
    assert_eq!(
        (listing.max_entries, listing.max_ids),
        (MAX_LISTED, MAX_LISTED_IDS)
    );
    let largest = MAX_LISTED_BYTES + MAX_LISTED_IDS * LISTED_ID_BYTES + ENVELOPE_BYTES;
    assert!(largest < MAX_FRAME_LEN, "{largest} bytes");
}
