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

#[tokio::test(start_paused = true)]
async fn a_fact_past_its_probe_bound_is_refused_at_its_path() {
    let mut peer = Peer::ready().await;
    let cases = [
        ("suggestedName", json!("n".repeat(256))),
        ("mime", json!(format!("application/{}", "x".repeat(1_013)))),
        ("size", json!(-1)),
    ];

    for (fact, value) in cases {
        let row = json!({ "input": URL, fact: value });

        let refused = refusal(&mut peer, json!({ "inputs": [row] })).await;

        let path = format!("inputs[0].{fact}");
        assert_eq!(refused, Some(json!({ "kind": "invalid_params", "path": path })));
    }
    assert_eq!(job_count(&mut peer).await, Some(0));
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
