//! What the command palette's Downloads group reads: `job.list` with the
//! query, `limit` 5, and the sort `added` descending (FEATURES §5
//! "Command palette"): the newest five matches of the engine's search,
//! whatever the window holds.

mod support;

use serde_json::{Value, json};
use support::Peer;

const FILMS: usize = 8;

async fn held_jobs(peer: &mut Peer) {
    let held = peer
        .ok("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    peer.ok("queue.pause", json!({ "id": held["id"] })).await;
    let films = (0..FILMS).map(|film| format!("https://example.com/film-{film}.mp4"));
    let inputs: Vec<String> = films.chain(["https://example.com/book.pdf".to_owned()]).collect();
    peer.ok(
        "job.add",
        json!({ "inputs": inputs, "options": { "queue": held["id"] } }),
    )
    .await;
}

fn ids(page: &Value) -> Vec<Value> {
    let jobs = page["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| job["id"].clone()).collect()
}

#[tokio::test(start_paused = true)]
async fn the_newest_five_matches_come_with_the_count_of_all_of_them() {
    let mut peer = Peer::ready().await;
    held_jobs(&mut peer).await;
    let oldest_first = ids(&peer.ok("job.list", json!({ "query": "film" })).await);

    let page = peer
        .ok(
            "job.list",
            json!({ "query": "film", "limit": 5, "sort": { "by": "added", "direction": "descending" } }),
        )
        .await;

    let newest: Vec<Value> = oldest_first.into_iter().rev().take(5).collect();
    assert_eq!(ids(&page), newest);
    assert_eq!(page["total"], FILMS);
    assert!(page.get("nextCursor").is_some(), "more matches follow");
}

#[tokio::test(start_paused = true)]
async fn the_engines_search_reads_the_host_as_well_as_the_name() {
    let mut peer = Peer::ready().await;
    held_jobs(&mut peer).await;

    let by_host = peer
        .ok("job.list", json!({ "query": "example", "limit": 5 }))
        .await;
    let none = peer
        .ok("job.list", json!({ "query": "nothing", "limit": 5 }))
        .await;

    assert_eq!(by_host["total"], FILMS + 1);
    assert_eq!(none["total"], 0);
}

#[tokio::test(start_paused = true)]
async fn a_word_is_found_by_its_start_and_not_by_some_of_its_letters() {
    let mut peer = Peer::ready().await;
    held_jobs(&mut peer).await;
    let total = async |peer: &mut Peer, query: &str| {
        let page = peer.ok("job.list", json!({ "query": query, "limit": 5 })).await;
        page["total"].clone()
    };

    assert_eq!(total(&mut peer, "fil").await, FILMS);
    assert_eq!(total(&mut peer, "ilm").await, 0, "the middle of a word");
    assert_eq!(total(&mut peer, "flm").await, 0, "letters of a word in order");
}
