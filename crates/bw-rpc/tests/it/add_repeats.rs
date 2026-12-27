use crate::support::{Peer, URL};
use serde_json::json;

const WITH_LOGIN: &str = "https://user:secret@example.com/file.bin";
const OTHER: &str = "https://example.com/other.bin";

fn inputs() -> serde_json::Value {
    json!([WITH_LOGIN, URL, OTHER])
}

async fn added(peer: &mut Peer, on_duplicate: &str) -> serde_json::Value {
    peer.ok(
        "job.add",
        json!({ "inputs": inputs(), "onDuplicate": on_duplicate }),
    )
    .await
}

#[tokio::test(start_paused = true)]
async fn a_repeat_names_the_earlier_row_it_repeats() {
    let mut peer = Peer::ready().await;

    let result = added(&mut peer, "error").await;

    assert_eq!(result["repeats"], json!([{ "index": 1, "of": 0 }]));
    assert_eq!(result["addedCount"], json!(2));
    assert_eq!(
        peer.ok("job.list", json!({})).await["jobs"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
}

#[tokio::test(start_paused = true)]
async fn repeats_are_reported_under_every_duplicate_rule() {
    for rule in ["error", "add", "skip", "replace"] {
        let mut peer = Peer::ready().await;

        let result = added(&mut peer, rule).await;

        assert_eq!(
            result["repeats"],
            json!([{ "index": 1, "of": 0 }]),
            "onDuplicate {rule}"
        );
        assert_eq!(result["addedCount"], json!(2), "onDuplicate {rule}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_repeat_of_an_existing_job_is_a_repeat_not_a_second_skip() {
    let mut peer = Peer::ready().await;
    peer.ok("job.add", json!({ "inputs": [URL] })).await;

    let result = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL, URL, OTHER], "onDuplicate": "skip" }),
        )
        .await;

    assert_eq!(result["skippedCount"], json!(1));
    assert_eq!(result["repeats"], json!([{ "index": 1, "of": 0 }]));
    assert_eq!(result["addedCount"], json!(1));
}

#[tokio::test(start_paused = true)]
async fn a_single_input_has_no_repeats_field() {
    let mut peer = Peer::ready().await;

    let result = peer.ok("job.add", json!({ "inputs": [URL] })).await;

    assert!(result.get("repeats").is_none());
    assert_eq!(result["addedCount"], json!(1));
}

#[tokio::test(start_paused = true)]
async fn repeats_point_at_the_first_row_and_are_sorted() {
    let mut peer = Peer::ready().await;

    let result = peer
        .ok(
            "job.add",
            json!({ "inputs": [URL, URL, URL, OTHER], "onDuplicate": "add" }),
        )
        .await;

    assert_eq!(
        result["repeats"],
        json!([{ "index": 1, "of": 0 }, { "index": 2, "of": 0 }])
    );
    assert_eq!(result["addedCount"], json!(2));
}
