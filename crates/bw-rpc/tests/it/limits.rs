mod support;

use bw_core::api::ErrorKind;
use bw_core::api::settings::SettingsView;
use serde_json::{Value, json};
use support::Peer;

fn error_kind(response: &bw_core::api::Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

#[tokio::test(start_paused = true)]
async fn the_engine_limit_is_set_and_read_back_as_its_setting() {
    let mut peer = Peer::ready().await;
    peer.ok("events.subscribe", json!({ "kinds": ["settings.changed"] }))
        .await;

    let set = peer
        .ok("engine.setLimits", json!({ "download": 5_000_000 }))
        .await;

    assert_eq!(set, json!({ "download": 5_000_000 }));
    let changed = peer.notification_named("settings.changed").await;
    assert_eq!(changed["settings"]["limits.download"], "5MB");
    let settings = peer.ok("settings.get", json!(null)).await;
    assert_eq!(settings["limits.download"], "5MB");
    let unchanged = peer.ok("engine.setLimits", json!({})).await;
    assert_eq!(
        unchanged,
        json!({ "download": 5_000_000 }),
        "absent keeps the limit"
    );
    let settings = peer.ok("settings.get", json!(null)).await;
    assert_eq!(settings["limits.download"], "5MB");
    let lifted = peer.ok("engine.setLimits", json!({ "download": null })).await;
    assert_eq!(
        lifted,
        json!({}),
        "null lifts it, and absent in the answer is unlimited"
    );
    let settings = peer.ok("settings.get", json!(null)).await;
    assert!(settings.get("limits.download").is_none(), "absent is unlimited");
}

/// The error's `data`, and its message, which names no key.
fn refusal(response: &bw_core::api::Response) -> (Value, String) {
    let error = response.error.as_ref().expect("refused");
    let data = error.data.clone();
    assert!(!error.message.contains("limits."), "{}", error.message);
    (data, error.message.clone())
}

fn out_of_range(field: &str) -> Value {
    json!({
        "kind": "invalid_input",
        "field": field,
        "rule": { "name": "outOfRange", "min": 1_000, "max": 100_000_000_000_u64 },
    })
}

#[tokio::test(start_paused = true)]
async fn a_refused_limit_names_its_field_and_rule_and_changes_nothing() {
    let mut peer = Peer::ready().await;

    let refused = peer.call("engine.setLimits", json!({ "download": 10 })).await;
    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
    let (data, message) = refusal(&refused);
    assert_eq!(data, out_of_range("download"));
    assert_eq!(message, "a speed limit must be from 1KB to 100GB per second");
    let patch = json!({ "limits.download": "10B" });
    let refused = peer.call("settings.patch", patch).await;
    assert_eq!(refusal(&refused).0, out_of_range("limits.download"));
    let patch = json!({ "limits.download": "fast" });
    let refused = peer.call("settings.patch", patch).await;
    let not_a_rate = json!({
        "kind": "invalid_input",
        "field": "limits.download",
        "rule": { "name": "notARate" },
    });
    assert_eq!(refusal(&refused).0, not_a_rate);
    let patch = json!({ "limits.presets": vec!["1MB"; 9] });
    let refused = peer.call("settings.patch", patch).await;
    let too_many = json!({
        "kind": "invalid_input",
        "field": "limits.presets",
        "rule": { "name": "tooManyPresets", "max": 8 },
    });
    assert_eq!(refusal(&refused).0, too_many);

    let settings = peer.ok("settings.get", json!(null)).await;
    assert!(settings.get("limits.download").is_none());
}

#[tokio::test(start_paused = true)]
async fn engine_limits_is_sent_when_the_limit_in_effect_changes() {
    let mut peer = Peer::ready().await;
    peer.ok("events.subscribe", json!({ "kinds": ["engine.limits"] }))
        .await;

    peer.ok("engine.setLimits", json!({ "download": 5_000_000 }))
        .await;
    let set = peer.notification_named("engine.limits").await;
    assert_eq!(set["download"], 5_000_000);
    peer.ok("settings.patch", json!({ "limits.download": "unlimited" }))
        .await;
    let lifted = peer.notification_named("engine.limits").await;
    assert!(lifted.get("download").is_none(), "absent is unlimited: {lifted}");
    peer.ok("settings.patch", json!({ "connections.per_job": 4 }))
        .await;
    peer.ok("engine.setLimits", json!({ "download": 2_000_000 }))
        .await;
    let next = peer.notification_named("engine.limits").await;
    assert_eq!(next["download"], 2_000_000, "another setting sent none");
}

#[tokio::test(start_paused = true)]
async fn a_queue_carries_its_limit_until_it_is_removed() {
    let mut peer = Peer::ready().await;

    let params = json!({ "name": "Night", "maxActive": 1, "downloadLimit": 2_000_000 });
    let created = peer.ok("queue.create", params).await;
    assert_eq!(created["downloadLimit"], 2_000_000);

    let id = created["id"].clone();
    let refused = peer
        .call("queue.update", json!({ "id": id, "downloadLimit": 999 }))
        .await;
    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
    assert_eq!(refusal(&refused).0, out_of_range("downloadLimit"));
    let params = json!({ "name": "Day", "maxActive": 1, "downloadLimit": 999 });
    let refused = peer.call("queue.create", params).await;
    assert_eq!(refusal(&refused).0, out_of_range("downloadLimit"));
    let lifted = peer
        .ok("queue.update", json!({ "id": id, "downloadLimit": null }))
        .await;
    assert!(lifted.get("downloadLimit").is_none(), "null removes the limit");
}

#[tokio::test(start_paused = true)]
async fn a_settings_view_without_presets_reads_as_none() {
    let mut peer = Peer::ready().await;
    let mut shown = peer.ok("settings.get", json!(null)).await;
    shown.as_object_mut().expect("an object").remove("limits.presets");

    let view: SettingsView = serde_json::from_value(shown).expect("reads without presets");

    assert!(view.limit_presets.is_empty());
}
