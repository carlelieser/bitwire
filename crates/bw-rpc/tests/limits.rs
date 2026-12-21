mod support;

use bw_core::api::ErrorKind;
use serde_json::json;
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
    let lifted = peer.ok("engine.setLimits", json!({ "download": null })).await;
    assert_eq!(lifted, json!({}), "absent is unlimited");
    let settings = peer.ok("settings.get", json!(null)).await;
    assert!(settings.get("limits.download").is_none(), "absent is unlimited");
}

#[tokio::test(start_paused = true)]
async fn a_limit_out_of_range_is_invalid_input_and_changes_nothing() {
    let mut peer = Peer::ready().await;

    let refused = peer.call("engine.setLimits", json!({ "download": 10 })).await;
    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
    let patch = json!({ "limits.download": "10B" });
    let refused = peer.call("settings.patch", patch).await;
    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));

    let settings = peer.ok("settings.get", json!(null)).await;
    assert!(settings.get("limits.download").is_none());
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
    let lifted = peer
        .ok("queue.update", json!({ "id": id, "downloadLimit": null }))
        .await;
    assert!(lifted.get("downloadLimit").is_none(), "null removes the limit");
}
