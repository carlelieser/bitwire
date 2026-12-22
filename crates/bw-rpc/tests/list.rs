mod support;

use serde_json::{Value, json};
use support::Peer;

const ALPHA: &str = "https://example.com/hang/alpha.iso";
const BETA: &str = "https://example.com/hang/beta.iso";
const GAMMA: &str = "https://example.com/hang/gamma.img";

async fn add(peer: &mut Peer, inputs: &[&str]) -> Vec<Value> {
    let result = peer.ok("job.add", json!({ "inputs": inputs })).await;
    let jobs = result["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| job["id"].clone()).collect()
}

fn ids(page: &Value) -> Vec<Value> {
    let jobs = page["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| job["id"].clone()).collect()
}

async fn listed(peer: &mut Peer, params: Value) -> Vec<Value> {
    ids(&peer.ok("job.list", params).await)
}

#[tokio::test(start_paused = true)]
async fn jobs_are_listed_oldest_first_whatever_their_queue_order() {
    let mut peer = Peer::ready().await;
    let added = add(&mut peer, &[ALPHA, BETA, GAMMA]).await;

    peer.ok("job.move", json!({ "ids": [added[2]], "to": "top" }))
        .await;

    assert_eq!(listed(&mut peer, json!({})).await, added);
}

#[tokio::test(start_paused = true)]
async fn a_query_matches_word_prefixes_of_the_name_url_and_host_in_any_case() {
    let mut peer = Peer::ready().await;
    let added = add(&mut peer, &[ALPHA, BETA, GAMMA]).await;

    let cases = [
        ("ALP", vec![added[0].clone()]),
        ("exam iso", vec![added[0].clone(), added[1].clone()]),
        ("hang gam", vec![added[2].clone()]),
        ("iso gamma", Vec::new()),
    ];
    for (query, expected) in cases {
        let found = listed(&mut peer, json!({ "query": query })).await;
        assert_eq!(found, expected, "query {query:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_query_pages_through_its_matches() {
    let mut peer = Peer::ready().await;
    let added = add(&mut peer, &[ALPHA, GAMMA, BETA]).await;

    let first = peer.ok("job.list", json!({ "query": "iso", "limit": 1 })).await;
    let params = json!({ "query": "iso", "limit": 1, "cursor": first["nextCursor"] });
    let second = peer.ok("job.list", params).await;

    assert_eq!(ids(&first), [added[0].clone()]);
    assert_eq!(ids(&second), [added[2].clone()]);
    assert!(second.get("nextCursor").is_none());
}

#[tokio::test(start_paused = true)]
async fn a_query_without_words_lists_no_jobs() {
    let mut peer = Peer::ready().await;
    add(&mut peer, &[ALPHA]).await;

    for query in ["", " -- ", "\"*\""] {
        let found = listed(&mut peer, json!({ "query": query })).await;
        assert!(found.is_empty(), "query {query:?}");
    }
}
