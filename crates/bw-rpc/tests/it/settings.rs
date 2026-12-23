use crate::support;

use crate::support::Peer;
use bw_app::Layers;
use bw_core::api::ErrorKind;
use bw_core::ports::ManagedPolicy;
use bw_testkit::fakes::MemoryStorage;
use serde_json::{Value, json};

fn error_kind(response: &bw_core::api::Response) -> Option<ErrorKind> {
    response.error.as_ref().and_then(|error| error.kind())
}

#[tokio::test(start_paused = true)]
async fn a_patch_answers_with_and_pushes_the_settings_in_effect() {
    let mut peer = Peer::ready().await;
    peer.ok("events.subscribe", json!({ "kinds": ["settings.changed"] }))
        .await;

    let patched = peer
        .ok(
            "settings.patch",
            json!({
                "connections.per_job": 4,
                "connections.per_host": 6,
                "connections.global": 100,
                "retry.cap": "10m"
            }),
        )
        .await;

    assert_eq!(patched["connections.per_job"], 4);
    assert_eq!(patched["connections.per_host"], 6);
    assert_eq!(patched["connections.global"], 100);
    assert_eq!(patched["retry.cap"], "10m");
    assert_eq!(patched["retry.max_attempts"], 10);
    assert_eq!(peer.ok("settings.get", json!(null)).await, patched);
    let changed = peer.notification_named("settings.changed").await;
    assert_eq!(changed["settings"], patched);
}

#[tokio::test(start_paused = true)]
async fn an_out_of_range_value_is_invalid_input_and_changes_nothing() {
    let mut peer = Peer::ready().await;
    let before = peer.ok("settings.get", json!(null)).await;

    let refused = peer
        .call(
            "settings.patch",
            json!({ "connections.per_job": 4, "connections.min_segment": "1KiB" }),
        )
        .await;
    let too_many = peer
        .call("settings.patch", json!({ "connections.global": 257 }))
        .await;
    assert_eq!(error_kind(&too_many), Some(ErrorKind::InvalidInput));

    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
    let message = &refused.error.as_ref().expect("an error").message;
    assert!(message.contains("connections.min_segment"), "{message}");
    assert_eq!(peer.ok("settings.get", json!(null)).await, before);
}

#[tokio::test(start_paused = true)]
async fn a_missing_download_folder_is_invalid_input_and_changes_nothing() {
    let mut peer = Peer::ready().await;
    let before = peer.ok("settings.get", json!(null)).await;
    let missing = support::folder().join("missing");

    let refused = peer
        .call("settings.patch", json!({ "storage.default_dir": missing }))
        .await;

    assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
    let message = &refused.error.as_ref().expect("an error").message;
    assert_eq!(message, "storage.default_dir is not an existing folder");
    assert_eq!(peer.ok("settings.get", json!(null)).await, before);
}

#[tokio::test(start_paused = true)]
async fn an_unknown_key_or_a_wrong_type_is_invalid_params() {
    let mut peer = Peer::ready().await;

    for params in [
        json!({ "connections.teleport": 1 }),
        json!({ "connections.per_job": "four" }),
    ] {
        let refused = peer.call("settings.patch", params.clone()).await;
        assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidParams), "{params}");
    }
}

#[tokio::test(start_paused = true)]
async fn reset_puts_the_named_settings_back() {
    let mut peer = Peer::ready().await;
    let before = peer.ok("settings.get", json!({})).await;
    peer.ok(
        "settings.patch",
        json!({ "connections.per_job": 4, "connections.per_host": 6, "retry.max_attempts": 3 }),
    )
    .await;

    let one = peer
        .ok(
            "settings.reset",
            json!({ "keys": ["connections.per_job", "connections.per_host"] }),
        )
        .await;
    let all = peer.ok("settings.reset", json!({})).await;

    assert_eq!(one["connections.per_job"], before["connections.per_job"]);
    assert_eq!(one["connections.per_host"], before["connections.per_host"]);
    assert_eq!(one["retry.max_attempts"], 3);
    assert_eq!(all, before);
}

#[tokio::test(start_paused = true)]
async fn a_reset_of_every_setting_keeps_the_categories_in_the_answer_and_the_event() {
    let mut peer = Peer::ready().await;
    let isos = json!([{ "id": "isos", "name": "ISOs", "extensions": ["iso"] }]);
    peer.ok(
        "settings.patch",
        json!({ "categories.user": isos, "connections.per_job": 4 }),
    )
    .await;
    peer.ok("events.subscribe", json!({ "kinds": ["settings.changed"] }))
        .await;

    let all = peer.ok("settings.reset", json!({})).await;

    assert_eq!(all["connections.per_job"], 8);
    assert_eq!(all["categories.user"], isos);
    let changed = peer.notification_named("settings.changed").await;
    assert_eq!(changed["settings"], all);
    let named = peer
        .ok("settings.reset", json!({ "keys": ["categories.user"] }))
        .await;
    assert_eq!(named["categories.user"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn the_insecure_hosts_are_reported_patched_whole_and_checked() {
    let mut peer = Peer::ready().await;
    let before = peer.ok("settings.get", json!(null)).await;

    let patched = peer
        .ok(
            "settings.patch",
            json!({ "tls.insecure_hosts": ["NAS.local", "10.0.0.2"] }),
        )
        .await;
    let wildcard = peer
        .call("settings.patch", json!({ "tls.insecure_hosts": ["*.local"] }))
        .await;
    let not_a_list = peer
        .call("settings.patch", json!({ "tls.insecure_hosts": "nas.local" }))
        .await;

    assert_eq!(before["tls.insecure_hosts"], json!([]));
    assert_eq!(before["sources"]["tls.insecure_hosts"]["layer"], "default");
    assert_eq!(patched["tls.insecure_hosts"], json!(["10.0.0.2", "nas.local"]));
    assert_eq!(patched["sources"]["tls.insecure_hosts"]["layer"], "stored");
    assert_eq!(error_kind(&wildcard), Some(ErrorKind::InvalidInput));
    let message = &wildcard.error.as_ref().expect("an error").message;
    assert_eq!(
        message,
        "tls.insecure_hosts \"*.local\" is a wildcard; list each host name"
    );
    assert_eq!(error_kind(&not_a_list), Some(ErrorKind::InvalidParams));
    assert_eq!(peer.ok("settings.get", json!(null)).await, patched);
}

/// A policy that sets `connections.per_job` and names a key the engine lacks.
async fn peer_under_policy() -> Peer {
    let Value::Object(values) = json!({ "connections.per_job": 6, "remote.enabled": false }) else {
        unreachable!("an object");
    };
    let policy = ManagedPolicy {
        origin: "/etc/bitwire/policy.toml".to_owned(),
        values,
        ..ManagedPolicy::default()
    };
    let layers = Layers {
        policy: Some(policy),
        ..Layers::default()
    };
    Peer::ready_with(MemoryStorage::default(), layers).await
}

#[tokio::test(start_paused = true)]
async fn a_patch_and_a_reset_of_a_policy_key_name_the_key_and_the_layer() {
    let mut peer = peer_under_policy().await;
    let before = peer.ok("settings.get", json!(null)).await;

    let patched = peer
        .call("settings.patch", json!({ "connections.per_job": 2 }))
        .await;
    let reset = peer
        .call("settings.reset", json!({ "keys": ["connections.per_job"] }))
        .await;

    for refused in [patched, reset] {
        assert_eq!(error_kind(&refused), Some(ErrorKind::InvalidInput));
        let error = refused.error.as_ref().expect("an error");
        assert_eq!(
            error.message,
            "connections.per_job is set by /etc/bitwire/policy.toml, which takes precedence"
        );
        assert_eq!(
            error.data["locked"],
            json!({ "key": "connections.per_job", "layer": "policy" })
        );
    }
    assert_eq!(peer.ok("settings.get", json!(null)).await, before);
    assert_eq!(before["sources"]["connections.per_job"]["layer"], "policy");
    assert_eq!(
        before["policy"],
        json!({
            "origin": "/etc/bitwire/policy.toml",
            "ignoredKeys": [
                { "key": "remote.enabled", "layer": "policy", "reason": "no_such_setting" }
            ],
        })
    );
}
