mod support;

use bw_core::api::ErrorKind;
use serde_json::{Value, json};
use support::{Peer, URL};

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
    assert_eq!(first["nextCursor"], added[0], "the cursor is the last job's id");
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

async fn settled(peer: &mut Peer, input: &str, state: &str) -> Value {
    let id = add(peer, &[input]).await.remove(0);
    loop {
        let event = peer.notification_named("job.state").await;
        if event["id"] == id && event["job"]["state"] == state {
            return id;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn filters_keep_the_jobs_that_match_every_one_given() {
    let mut peer = Peer::ready().await;
    peer.serve(URL, b"twelve bytes");
    peer.ok("events.subscribe", json!({ "kinds": ["job.state"] }))
        .await;
    let other = peer
        .ok("queue.create", json!({ "name": "Other", "maxActive": 2 }))
        .await["id"]
        .clone();
    let complete = settled(&mut peer, URL, "complete").await;
    let failed = settled(&mut peer, "https://example.com/missing.iso", "failed").await;
    let params = json!({ "inputs": [ALPHA], "options": { "queue": other } });
    let aside = peer.ok("job.add", params).await["jobs"][0]["id"].clone();
    let added = peer.ok("job.get", json!({ "id": aside })).await["createdAt"].clone();

    let cases = [
        (
            json!({ "states": ["failed", "complete"] }),
            vec![complete.clone(), failed.clone()],
        ),
        (json!({ "queue": other }), vec![aside.clone()]),
        (json!({ "minSize": 12, "maxSize": 12 }), vec![complete.clone()]),
        (json!({ "minSize": 13 }), Vec::new()),
        (
            json!({ "addedSince": added, "query": "alpha" }),
            vec![aside.clone()],
        ),
        (json!({ "addedBefore": added }), Vec::new()),
        (
            json!({ "states": ["failed"], "query": "missing" }),
            vec![failed.clone()],
        ),
    ];
    for (params, expected) in cases {
        let found = listed(&mut peer, params.clone()).await;
        assert_eq!(found, expected, "params {params}");
    }
}

/// A malformed filter or sort, the kind it is refused with, and the
/// field the refusal names (none for a param no client words its refusal by).
fn refused_lists() -> [(Value, ErrorKind, Value); 8] {
    let unknown_queue = "01HF8Q2K0000000000000000QQ";
    let invalid = ErrorKind::InvalidParams;
    [
        (json!({ "states": [] }), invalid, json!("states")),
        (json!({ "states": ["downloading"] }), invalid, json!("states")),
        (json!({ "queue": "not a queue" }), invalid, json!("queue")),
        (
            json!({ "queue": unknown_queue }),
            ErrorKind::NotFound,
            json!("queue"),
        ),
        (
            json!({ "category": "nothing" }),
            ErrorKind::InvalidInput,
            json!("category"),
        ),
        (
            json!({ "sort": { "by": "speed", "direction": "ascending" } }),
            invalid,
            json!("sort"),
        ),
        (json!({ "minSize": -1 }), invalid, Value::Null),
        (json!({ "state": "failed" }), invalid, Value::Null),
    ]
}

#[tokio::test(start_paused = true)]
async fn malformed_filters_and_sorts_are_refused_naming_the_field() {
    let mut peer = Peer::ready().await;
    for (params, kind, field) in refused_lists() {
        let response = peer.call("job.list", params.clone()).await;
        let error = response.error.expect("a refusal");
        assert_eq!(error.kind(), Some(kind), "params {params}");
        assert_eq!(error.data["field"], field, "params {params}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_query_past_a_limit_is_refused_with_the_limit() {
    let mut peer = Peer::ready().await;
    let words: Vec<String> = (0..17).map(|n| format!("w{n}x")).collect();
    let cases = [
        (words.join(" "), json!({ "name": "tooManyWords", "max": 16 })),
        ("a".repeat(1_025), json!({ "name": "tooLong", "maxBytes": 1_024 })),
    ];
    for (query, limit) in cases {
        let response = peer.call("job.list", json!({ "query": query })).await;
        let error = response.error.expect("a refusal");

        assert_eq!(error.kind(), Some(ErrorKind::InvalidParams));
        assert_eq!(error.data["field"], "query");
        assert_eq!(error.data["queryLimit"], limit);
    }
}

#[tokio::test(start_paused = true)]
async fn repeated_words_count_once() {
    let mut peer = Peer::ready().await;
    let added = add(&mut peer, &[ALPHA]).await;
    let query = ["alpha", "ALPHA", "alp", "a"].repeat(20).join(" ");

    assert_eq!(listed(&mut peer, json!({ "query": query })).await, added);
}
