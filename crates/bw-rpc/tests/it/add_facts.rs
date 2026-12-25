//! An entry's facts on `job.add` (PLUGINS §7.5, FEATURES F-3.6, A-138):
//! checked against `job.probe`'s bounds, and part of the row its add key
//! is held for (ARCHITECTURE §9.2), as is starting paused.

use crate::support::keyed::{KEY, job_count, refusal, refused_key};
use crate::support::{Peer, URL};
use serde_json::{Value, json};

/// A keyed row of `URL` that its probe named `name`.
fn named(name: &str) -> Value {
    json!({ "input": URL, "key": KEY, "suggestedName": name, "mime": "application/zip", "size": 12 })
}

/// 2^64, one past the largest size, as the wire reads it.
fn past_u64() -> Value {
    serde_json::from_str("18446744073709551616").expect("a number")
}

/// Asserts that a row whose `fact` is `value` is refused at its path.
async fn assert_fact_refused(peer: &mut Peer, fact: &str, value: Value) {
    let row = json!({ "input": URL, fact: value });

    let refused = refusal(peer, json!({ "inputs": [row] })).await;

    let path = format!("inputs[0].{fact}");
    assert_eq!(
        refused,
        Some(json!({ "kind": "invalid_params", "path": path })),
        "{fact}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_fact_past_its_probe_bound_is_refused_at_its_path() {
    let mut peer = Peer::ready().await;
    let cases = [
        ("suggestedName", json!("n".repeat(256))),
        ("mime", json!(format!("application/{}", "x".repeat(1_013)))),
        ("size", json!(-1)),
        ("size", json!(1.5)),
        ("size", past_u64()),
    ];

    for (fact, value) in cases {
        assert_fact_refused(&mut peer, fact, value).await;
    }
    assert_eq!(job_count(&mut peer).await, Some(0));
}

#[tokio::test(start_paused = true)]
async fn a_size_that_is_not_a_number_is_refused_at_its_path() {
    let mut peer = Peer::ready().await;

    for value in [json!("12"), json!(true), json!([]), json!({})] {
        assert_fact_refused(&mut peer, "size", value).await;
    }
    assert_eq!(job_count(&mut peer).await, Some(0));
}

#[tokio::test(start_paused = true)]
async fn facts_at_their_probe_bounds_and_a_null_size_are_taken() {
    let mut peer = Peer::ready().await;
    let mime = format!("application/{}", "x".repeat(1_012));
    let sizes = [json!(0), json!(u64::MAX), Value::Null];
    let rows: Vec<Value> = sizes
        .into_iter()
        .enumerate()
        .map(|(row, size)| {
            let input = format!("{URL}?row={row}");
            json!({ "input": input, "suggestedName": "n".repeat(255), "mime": mime, "size": size })
        })
        .collect();

    let added = peer
        .call("job.add", json!({ "inputs": rows, "onDuplicate": "add" }))
        .await;

    assert!(added.error.is_none(), "{:?}", added.error);
    assert_eq!(job_count(&mut peer).await, Some(3));
}

#[tokio::test(start_paused = true)]
async fn a_resend_with_another_suggested_name_is_a_key_conflict() {
    let mut peer = Peer::ready().await;
    peer.ok("job.add", json!({ "inputs": [named("a.zip")] })).await;

    let refused = refusal(&mut peer, json!({ "inputs": [named("b.zip")] })).await;

    assert_eq!(refused, refused_key(0));
    assert_eq!(job_count(&mut peer).await, Some(1));
}

#[tokio::test(start_paused = true)]
async fn a_resend_that_flips_paused_is_a_key_conflict() {
    let mut peer = Peer::ready().await;
    let row = json!({ "input": URL, "key": KEY });
    let paused = json!({ "inputs": [row], "options": { "start": "paused" } });
    peer.ok("job.add", paused).await;

    let refused = refusal(&mut peer, json!({ "inputs": [row] })).await;

    assert_eq!(refused, refused_key(0));
    assert_eq!(job_count(&mut peer).await, Some(1));
}
