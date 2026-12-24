//! `history.retention` over the wire (FEATURES F-3.4): a refusal carries
//! its rule and range for the client to word, and the value is shown back
//! grammatically.

use crate::support;

use serde_json::{Value, json};
use support::Peer;

async fn refused(peer: &mut Peer, text: &str) -> (Value, String) {
    let response = peer
        .call("settings.patch", json!({ "history.retention": text }))
        .await;
    let error = response.error.expect("refused");
    (error.data, error.message)
}

fn refusal(rule: Value) -> Value {
    json!({ "kind": "invalid_input", "field": "history.retention", "rule": rule })
}

#[tokio::test(start_paused = true)]
async fn a_refused_retention_names_its_rule_and_range() {
    let mut peer = Peer::ready().await;
    let days = json!({ "unit": "days", "min": 1, "max": 36_500 });
    let items = json!({ "unit": "items", "min": 1, "max": 1_000_000 });

    let (data, message) = refused(&mut peer, "40000d").await;
    assert_eq!(data, refusal(json!({ "name": "tooLarge", "range": days })));
    assert_eq!(
        message,
        "history.retention is too large: keep from 1 to 36500 days"
    );
    let (data, _) = refused(&mut peer, "0 items").await;
    assert_eq!(data, refusal(json!({ "name": "tooSmall", "range": items })));
    let (data, _) = refused(&mut peer, "x items").await;
    assert_eq!(data, refusal(json!({ "name": "notACount" })));
    let (data, message) = refused(&mut peer, "soon").await;
    assert_eq!(data, refusal(json!({ "name": "notARetention" })));
    assert_eq!(
        message,
        "history.retention must be \"forever\", a number of days such as \"30d\", or a number of downloads such as \"500 items\""
    );

    let settings = peer.ok("settings.get", json!(null)).await;
    assert_eq!(settings["history.retention"], "forever", "nothing changed");
}

#[tokio::test(start_paused = true)]
async fn one_item_is_taken_and_shown_back_as_one_item() {
    let mut peer = Peer::ready().await;

    let patched = peer
        .ok("settings.patch", json!({ "history.retention": "1 ITEMS" }))
        .await;

    assert_eq!(patched["history.retention"], "1 item");
}

#[tokio::test(start_paused = true)]
async fn the_count_of_a_value_is_answered_and_its_refusal_is_typed() {
    let mut peer = Peer::ready().await;

    let counted = peer
        .ok("history.countExpired", json!({ "retention": "30d" }))
        .await;
    let response = peer
        .call("history.countExpired", json!({ "retention": "0d" }))
        .await;

    // A first start: the engine watches the clock for an hour before it
    // ages days by it.
    let pending = json!({ "count": 0, "remainingSeconds": 3_600 });
    assert_eq!(counted, json!({ "count": 0, "pending": pending }));
    let range = json!({ "unit": "days", "min": 1, "max": 36_500 });
    let error = response.error.expect("refused");
    assert_eq!(error.data, refusal(json!({ "name": "tooSmall", "range": range })));
}
