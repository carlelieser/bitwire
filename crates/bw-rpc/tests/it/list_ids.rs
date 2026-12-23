//! `job.list` with `fields: "ids"` and with an `ids` filter: the ids of a
//! page in its order, paged by the same cursor, and only the jobs named.

mod support;

use bw_core::api::ErrorKind;
use serde_json::{Value, json};
use support::Peer;

const INPUTS: [&str; 3] = [
    "https://example.com/ids/beta.iso",
    "https://example.com/ids/Alpha.iso",
    "https://example.com/ids/gamma.img",
];
const UNKNOWN: &str = "01J00000000000000000000000";

async fn added(peer: &mut Peer) -> Vec<Value> {
    let result = peer.ok("job.add", json!({ "inputs": INPUTS })).await;
    let jobs = result["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| job["id"].clone()).collect()
}

fn job_ids(page: &Value) -> Vec<Value> {
    let jobs = page["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| job["id"].clone()).collect()
}

/// Every page of `params`, one at a time, as `read` takes ids from each.
async fn paged(peer: &mut Peer, mut params: Value, read: fn(&Value) -> Vec<Value>) -> Vec<Value> {
    params["limit"] = json!(1);
    let mut listed = Vec::new();
    loop {
        let page = peer.ok("job.list", params.clone()).await;
        listed.extend(read(&page));
        let Some(cursor) = page.get("nextCursor") else {
            return listed;
        };
        params["cursor"] = cursor.clone();
    }
}

#[tokio::test(start_paused = true)]
async fn ids_alone_come_in_the_pages_and_order_of_the_jobs() {
    let mut peer = Peer::ready().await;
    added(&mut peer).await;
    let sorts = [
        json!({}),
        json!({ "sort": { "by": "name", "direction": "descending" } }),
        json!({ "sort": { "by": "state", "direction": "ascending" }, "query": "iso" }),
    ];

    for params in sorts {
        let jobs = paged(&mut peer, params.clone(), job_ids).await;
        let mut ids_only = params.clone();
        ids_only["fields"] = json!("ids");
        let ids = paged(&mut peer, ids_only.clone(), |page| {
            page["ids"].as_array().expect("ids").clone()
        })
        .await;
        assert_eq!(ids, jobs, "{params}");

        let first = peer.ok("job.list", ids_only).await;
        assert_eq!(first["jobs"], json!([]), "{params}");
        assert_eq!(first["total"], json!(jobs.len()), "{params}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_ids_filter_keeps_only_the_jobs_named() {
    let mut peer = Peer::ready().await;
    let added = added(&mut peer).await;

    let params = json!({ "ids": [added[2], UNKNOWN, added[0]], "fields": "ids" });
    let named = peer.ok("job.list", params).await;
    let params = json!({ "ids": [added[2], added[0]], "query": "iso" });
    let searched = peer.ok("job.list", params).await;

    assert_eq!(named["ids"], json!([added[0], added[2]]));
    assert!(named.get("total").is_none(), "{named}");
    assert!(searched.get("total").is_none(), "{searched}");
    assert_eq!(job_ids(&searched), [added[0].clone()]);
}

#[tokio::test(start_paused = true)]
async fn an_ids_filter_out_of_bounds_is_refused() {
    let mut peer = Peer::ready().await;
    let too_many: Vec<String> = (0..1_001).map(|_| UNKNOWN.to_owned()).collect();

    for ids in [json!([]), json!(too_many), json!(["not-an-id"])] {
        let response = peer.call("job.list", json!({ "ids": ids })).await;
        let error = response.error.expect("a refusal");
        assert_eq!(error.kind(), Some(ErrorKind::InvalidParams));
        assert_eq!(error.data["field"], "ids");
    }
    let response = peer.call("job.list", json!({ "fields": "names" })).await;
    assert_eq!(
        response.error.expect("a refusal").kind(),
        Some(ErrorKind::InvalidParams)
    );
}
