//! `job.list` pages end before the view that would pass the listing's bound
//! (ARCHITECTURE §9.2), at a cursor the store gave, so a client that pages
//! on the cursor reads every job once, in order, by ids too. The bounds are
//! set small, so each is reached with a few jobs.

use std::sync::Arc;

use bw_core::api::listing::{Listing, MAX_LISTED, encoded_len};
use bw_core::ids::JobId;
use bw_core::ports::{StatePort, StateWrite};
use bw_rpc::Bounds;
use bw_testkit::fakes::{MemoryState, MemoryStorage};
use serde_json::{Value, json};

use crate::support::{Peer, Setup};

const MISSING: &str = "01JZ0000000000000000000000";

/// A peer whose listings hold `max_entries` views of at most `max_bytes`,
/// and the state it reads, which counts the reads.
async fn bounded(max_entries: usize, max_bytes: usize) -> (Peer, Arc<MemoryState>) {
    let state = Arc::new(MemoryState::default());
    let bounds = Bounds {
        listing: Listing {
            max_entries,
            max_bytes,
            ..Listing::default()
        },
        ..Bounds::default()
    };
    let setup = Setup {
        bounds,
        state: Arc::clone(&state),
        ..Setup::default()
    };
    (Peer::ready_in(MemoryStorage::default(), setup).await, state)
}

/// `count` jobs in a paused queue, so they stay as they are; their ids.
async fn add_held(peer: &mut Peer, count: usize) -> Vec<Value> {
    let held = peer
        .ok("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    peer.ok("queue.pause", json!({ "id": held["id"] })).await;
    let inputs: Vec<String> = (0..count)
        .map(|index| format!("https://example.com/file-{index}.bin"))
        .collect();
    let added = peer
        .ok(
            "job.add",
            json!({ "inputs": inputs, "options": { "queue": held["id"] } }),
        )
        .await;
    added["ids"].as_array().expect("ids").clone()
}

/// Every page of `params`, following `nextCursor`.
async fn pages(peer: &mut Peer, params: Value) -> Vec<Value> {
    let mut pages = Vec::new();
    let mut cursor = Value::Null;
    loop {
        let mut asked = params.clone();
        if !cursor.is_null() {
            asked["cursor"] = cursor;
        }
        let page = peer.ok("job.list", asked).await;
        cursor = page.get("nextCursor").cloned().unwrap_or(Value::Null);
        pages.push(page);
        if cursor.is_null() {
            return pages;
        }
    }
}

fn ids_of(pages: &[Value]) -> Vec<Value> {
    pages
        .iter()
        .flat_map(|page| page["jobs"].as_array().expect("jobs").iter())
        .map(|job| job["id"].clone())
        .collect()
}

/// The bytes of one job's view in this test, as `job.get` gives it.
async fn view_bytes(peer: &mut Peer, id: &Value) -> usize {
    encoded_len(&peer.ok("job.get", json!({ "id": id })).await)
}

#[tokio::test(start_paused = true)]
async fn a_page_ends_before_the_view_past_the_bytes_and_the_next_follows_on() {
    let (mut peer, _) = bounded(MAX_LISTED, 2_000).await;
    let ids = add_held(&mut peer, 9).await;
    let one = view_bytes(&mut peer, &ids[0]).await;
    let fit = (2_000 - 2) / (one + 1);
    assert!((2..9).contains(&fit), "{fit} views of {one} bytes fit");

    let pages = pages(&mut peer, json!({ "limit": 100 })).await;

    assert_eq!(ids_of(&pages), ids);
    assert_eq!(pages[0]["jobs"].as_array().map(Vec::len), Some(fit));
    assert_eq!(pages[0]["total"], json!(9));
    for page in &pages {
        assert!(encoded_len(&page["jobs"]) <= 2_000);
    }
}

#[tokio::test(start_paused = true)]
async fn a_page_cut_short_costs_one_more_read_and_one_whole_costs_none() {
    let (mut peer, state) = bounded(3, usize::MAX).await;
    add_held(&mut peer, 7).await;

    let before = state.job_list_reads();
    let cut = peer.ok("job.list", json!({ "limit": 5 })).await;
    let after_cut = state.job_list_reads();
    let whole = peer.ok("job.list", json!({ "limit": 3 })).await;

    assert_eq!(cut["jobs"].as_array().map(Vec::len), Some(3));
    assert_eq!(cut["nextCursor"], whole["nextCursor"]);
    assert_eq!(after_cut - before, 2);
    assert_eq!(state.job_list_reads() - after_cut, 1);
}

/// A job that grows between the read that was cut short and the read for
/// as many as fitted is measured again, so the page stays within the
/// bytes at one more read, each read asking for fewer.
#[tokio::test(start_paused = true)]
async fn a_page_whose_jobs_grow_between_reads_is_measured_again() {
    let (mut peer, state) = bounded(MAX_LISTED, 2_000).await;
    let ids = add_held(&mut peer, 9).await;
    let one = view_bytes(&mut peer, &ids[0]).await;
    let first: JobId = ids[0].as_str().and_then(|id| id.parse().ok()).expect("id");
    let mut grown = state.job(first).await.expect("read").expect("job");
    grown.name = format!("{}.bin", "x".repeat(2 * one));
    state.after_next_list(vec![StateWrite::PutJob(Box::new(grown))]);

    let before = state.job_list_reads();
    let page = peer.ok("job.list", json!({ "limit": 100 })).await;

    assert!(
        encoded_len(&page["jobs"]) <= 2_000,
        "{} bytes",
        encoded_len(&page["jobs"])
    );
    assert_eq!(state.job_list_reads() - before, 3);
    assert_eq!(page["jobs"][0]["id"], ids[0]);
}

/// The cut landing on the last job ends the list there: no empty page
/// follows it.
#[tokio::test(start_paused = true)]
async fn a_cut_on_the_last_job_leaves_no_page_after_it() {
    let (mut peer, _) = bounded(3, usize::MAX).await;
    let ids = add_held(&mut peer, 9).await;

    let pages = pages(&mut peer, json!({ "limit": 100 })).await;

    assert_eq!(ids_of(&pages), ids);
    assert_eq!(pages.len(), 3);
    assert!(pages[2].get("nextCursor").is_none_or(Value::is_null));
}

#[tokio::test(start_paused = true)]
async fn a_sorted_list_cut_by_bytes_reads_every_job_once_in_its_order() {
    let (mut peer, _) = bounded(MAX_LISTED, 2_000).await;
    let mut ids = add_held(&mut peer, 7).await;
    ids.reverse();

    let sort = json!({ "by": "name", "direction": "descending" });
    let pages = pages(&mut peer, json!({ "limit": 100, "sort": sort })).await;

    assert!(pages.len() > 1, "{} pages", pages.len());
    assert_eq!(ids_of(&pages), ids);
}

#[tokio::test(start_paused = true)]
async fn a_read_by_ids_pages_on_the_cursor_and_an_id_of_no_job_is_in_no_page() {
    let (mut peer, _) = bounded(MAX_LISTED, 2_000).await;
    let ids = add_held(&mut peer, 7).await;
    let mut asked = ids.clone();
    asked.insert(3, json!(MISSING));

    let pages = pages(&mut peer, json!({ "ids": asked, "limit": 100 })).await;

    assert!(pages.len() > 1, "{} pages", pages.len());
    assert_eq!(ids_of(&pages), ids);
}

#[tokio::test(start_paused = true)]
async fn a_view_past_the_bytes_alone_is_listed_one_a_page() {
    let (mut peer, _) = bounded(MAX_LISTED, 10).await;
    let ids = add_held(&mut peer, 3).await;

    let pages = pages(&mut peer, json!({ "limit": 100 })).await;

    assert_eq!(pages.len(), 3);
    assert_eq!(ids_of(&pages), ids);
}
