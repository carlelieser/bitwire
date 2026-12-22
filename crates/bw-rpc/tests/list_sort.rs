mod support;

use bw_core::api::ErrorKind;
use serde_json::{Value, json};
use support::Peer;

const INPUTS: [&str; 3] = [
    "https://example.com/sort/beta.iso",
    "https://example.com/sort/Alpha.iso",
    "https://example.com/sort/gamma.img",
];

async fn added(peer: &mut Peer) -> Vec<Value> {
    let result = peer.ok("job.add", json!({ "inputs": INPUTS })).await;
    let jobs = result["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| job["id"].clone()).collect()
}

fn ids(page: &Value) -> Vec<Value> {
    let jobs = page["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| job["id"].clone()).collect()
}

/// Every page of `params`, one job at a time.
async fn paged(peer: &mut Peer, mut params: Value) -> Vec<Value> {
    params["limit"] = json!(1);
    let mut listed = Vec::new();
    loop {
        let page = peer.ok("job.list", params.clone()).await;
        listed.extend(ids(&page));
        let Some(cursor) = page.get("nextCursor") else {
            return listed;
        };
        params["cursor"] = cursor.clone();
    }
}

#[tokio::test(start_paused = true)]
async fn a_sort_orders_every_page_and_descending_is_its_reverse() {
    let mut peer = Peer::ready().await;
    let added = added(&mut peer).await;
    let by_name = vec![added[1].clone(), added[0].clone(), added[2].clone()];

    for (direction, expected) in [
        ("ascending", by_name.clone()),
        ("descending", by_name.into_iter().rev().collect()),
    ] {
        let params = json!({ "sort": { "by": "name", "direction": direction } });
        assert_eq!(paged(&mut peer, params).await, expected, "{direction}");
    }
    let params = json!({ "sort": { "by": "added", "direction": "descending" }, "query": "iso" });
    let newest_first = paged(&mut peer, params).await;
    assert_eq!(newest_first, [added[1].clone(), added[0].clone()]);
}

#[tokio::test(start_paused = true)]
async fn the_first_page_tells_how_many_jobs_match_in_all() {
    let mut peer = Peer::ready().await;
    added(&mut peer).await;

    let first = peer.ok("job.list", json!({ "limit": 1 })).await;
    let found = peer.ok("job.list", json!({ "query": "iso", "limit": 1 })).await;
    let second = peer
        .ok("job.list", json!({ "limit": 1, "cursor": first["nextCursor"] }))
        .await;
    let none = peer.ok("job.list", json!({ "query": "zzz" })).await;

    assert_eq!(first["total"], 3);
    assert_eq!(found["total"], 2);
    assert!(second.get("total").is_none());
    assert_eq!(none["total"], 0);
}

#[tokio::test(start_paused = true)]
async fn a_cursor_of_another_order_or_not_sent_by_job_list_is_refused() {
    let mut peer = Peer::ready().await;
    added(&mut peer).await;
    let by_name = json!({ "by": "name", "direction": "ascending" });
    let by_size = json!({ "by": "size", "direction": "ascending" });
    let unsorted = peer.ok("job.list", json!({ "limit": 1 })).await["nextCursor"].clone();
    let named = peer.ok("job.list", json!({ "limit": 1, "sort": by_name })).await["nextCursor"].clone();

    let cases = [
        json!({ "cursor": unsorted, "sort": by_name }),
        json!({ "cursor": named }),
        json!({ "cursor": named, "sort": by_size }),
        json!({ "cursor": named, "sort": { "by": "name", "direction": "descending" } }),
        json!({ "cursor": "name.asc.not-an-id.ubuntu", "sort": by_name }),
        json!({ "cursor": "size.asc.01J00000000000000000000000.big", "sort": by_size }),
        json!({ "cursor": "garbage" }),
        json!({ "cursor": "a.b.c" }),
    ];
    for params in cases {
        let response = peer.call("job.list", params.clone()).await;
        let error = response.error.expect("a refusal");
        assert_eq!(error.kind(), Some(ErrorKind::InvalidParams), "params {params}");
        assert_eq!(error.data["field"], "cursor", "params {params}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_unknown_sort_is_refused() {
    let mut peer = Peer::ready().await;

    for sort in [
        json!({ "by": "speed", "direction": "ascending" }),
        json!({ "by": "name" }),
    ] {
        let response = peer.call("job.list", json!({ "sort": sort })).await;
        let error = response.error.as_ref().and_then(|error| error.kind());
        assert_eq!(error, Some(ErrorKind::InvalidParams), "sort {sort}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_queue_lists_by_position_after_a_move() {
    let mut peer = Peer::ready().await;
    let added = added(&mut peer).await;
    peer.ok("job.move", json!({ "ids": [added[2]], "to": "top" }))
        .await;
    let moved = vec![added[2].clone(), added[0].clone(), added[1].clone()];

    for (direction, expected) in [
        ("ascending", moved.clone()),
        ("descending", moved.into_iter().rev().collect()),
    ] {
        let params = json!({ "sort": { "by": "position", "direction": direction } });
        assert_eq!(paged(&mut peer, params).await, expected, "{direction}");
    }
}
