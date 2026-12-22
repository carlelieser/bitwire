//! The managed policy locks the keys it sets, above every other layer
//! (ARCHITECTURE §12.4).

mod support;

use std::sync::Arc;

use bw_app::{AppError, ConfigFile, Layers};
use bw_core::api::settings::{SettingLayer, SettingsPatch, SettingsView};
use bw_core::ports::{ManagedPolicy, StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};
use support::{Fixture, GatedProtocol, Setup};

const ORIGIN: &str = "/etc/bitwire/policy.toml";

fn policy(values: Value) -> Option<ManagedPolicy> {
    let Value::Object(values) = values else {
        panic!("policy values are an object");
    };
    Some(ManagedPolicy {
        origin: ORIGIN.to_owned(),
        values,
    })
}

async fn start(layers: Layers, state: Arc<MemoryState>) -> Result<Fixture, AppError> {
    let setup = Setup {
        state,
        layers,
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::open()).await
}

fn locking_per_job(value: u64) -> Layers {
    Layers {
        policy: policy(json!({ "connections.per_job": value })),
        ..Layers::default()
    }
}

fn per_job(count: u16) -> SettingsPatch {
    SettingsPatch {
        connections_per_job: Some(count),
        ..SettingsPatch::default()
    }
}

fn locked(error: AppError) -> (String, SettingLayer, String) {
    match error {
        AppError::Locked { key, layer, origin } => (key, layer, origin),
        other => panic!("refused for another reason: {other}"),
    }
}

fn source_layer(view: &SettingsView, key: &str) -> SettingLayer {
    view.sources[key].layer
}

#[tokio::test(start_paused = true)]
async fn the_policy_wins_over_every_other_layer_and_names_itself() {
    let state = Arc::new(MemoryState::default());
    state
        .commit(vec![StateWrite::PutSetting {
            key: "connections.per_job".to_owned(),
            value: "3".to_owned(),
        }])
        .await
        .expect("store");
    let Value::Object(values) = json!({ "connections.per_job": 2 }) else {
        unreachable!("an object");
    };
    let layers = Layers {
        file: Some(ConfigFile {
            path: support::folder().join("config.toml"),
            values,
        }),
        environment: vec![("BITWIRE_CONNECTIONS_PER_JOB".into(), "4".into())],
        flags: vec![("connections.per_job".into(), "5".into())],
        ..locking_per_job(6)
    };

    let view = start(layers, state).await.expect("start").engine.settings();

    assert_eq!(view.connections_per_job, 6);
    let source = &view.sources["connections.per_job"];
    assert_eq!(source.layer, SettingLayer::Policy);
    assert_eq!(source.origin.as_deref(), Some(ORIGIN));
    assert_eq!(source_layer(&view, "connections.per_host"), SettingLayer::Default);
}

#[tokio::test(start_paused = true)]
async fn a_patch_to_a_locked_key_is_refused_with_the_key_and_layer_and_stores_nothing() {
    let state = Arc::new(MemoryState::default());
    let fixture = start(locking_per_job(6), Arc::clone(&state))
        .await
        .expect("start");

    let refused = fixture
        .engine
        .patch_settings(&per_job(2))
        .await
        .expect_err("refused");

    let (key, layer, origin) = locked(refused);
    assert_eq!(
        (key.as_str(), layer),
        ("connections.per_job", SettingLayer::Policy)
    );
    assert_eq!(origin, ORIGIN);
    assert_eq!(fixture.engine.settings().connections_per_job, 6);
    assert_eq!(state.setting("connections.per_job").await.expect("read"), None);
}

#[tokio::test(start_paused = true)]
async fn a_patch_that_names_a_locked_key_among_others_changes_none_of_them() {
    let fixture = start(locking_per_job(6), Arc::default()).await.expect("start");
    let before = fixture.engine.settings();
    let patch = SettingsPatch {
        connections_per_host: Some(20),
        ..per_job(2)
    };

    let refused = fixture.engine.patch_settings(&patch).await;

    assert!(matches!(refused, Err(AppError::Locked { .. })), "{refused:?}");
    assert_eq!(fixture.engine.settings(), before);
}

#[tokio::test(start_paused = true)]
async fn a_key_the_policy_does_not_name_stays_changeable() {
    let fixture = start(locking_per_job(6), Arc::default()).await.expect("start");
    let patch = SettingsPatch {
        connections_per_host: Some(20),
        ..SettingsPatch::default()
    };

    let view = fixture.engine.patch_settings(&patch).await.expect("patch");

    assert_eq!(view.connections_per_host, 20);
    assert_eq!(source_layer(&view, "connections.per_host"), SettingLayer::Stored);
    assert_eq!(source_layer(&view, "connections.per_job"), SettingLayer::Policy);
}

#[tokio::test(start_paused = true)]
async fn resetting_a_locked_key_by_name_is_refused_and_resets_none_of_the_keys() {
    let fixture = start(locking_per_job(6), Arc::default()).await.expect("start");
    let patch = SettingsPatch {
        connections_per_host: Some(20),
        ..SettingsPatch::default()
    };
    let before = fixture.engine.patch_settings(&patch).await.expect("patch");
    let keys = vec![
        "connections.per_host".to_owned(),
        "connections.per_job".to_owned(),
    ];

    let refused = fixture
        .engine
        .reset_settings(Some(keys))
        .await
        .expect_err("refused");

    let (key, layer, _) = locked(refused);
    assert_eq!(
        (key.as_str(), layer),
        ("connections.per_job", SettingLayer::Policy)
    );
    assert_eq!(fixture.engine.settings(), before);
}

#[tokio::test(start_paused = true)]
async fn resetting_every_key_resets_the_rest_and_leaves_a_locked_key_as_set() {
    let fixture = start(locking_per_job(6), Arc::default()).await.expect("start");
    let patch = SettingsPatch {
        connections_per_host: Some(20),
        ..SettingsPatch::default()
    };
    fixture.engine.patch_settings(&patch).await.expect("patch");

    let view = fixture.engine.reset_settings(None).await.expect("reset");

    assert_eq!(view.connections_per_host, 16, "the default");
    assert_eq!(view.connections_per_job, 6, "the policy's");
    assert_eq!(source_layer(&view, "connections.per_job"), SettingLayer::Policy);
}

#[tokio::test(start_paused = true)]
async fn a_switch_set_as_one_or_zero_reads_as_a_switch() {
    let layers = Layers {
        policy: policy(json!({ "update.check": 0, "clipboard.enabled": 1 })),
        ..Layers::default()
    };

    let view = start(layers, Arc::default())
        .await
        .expect("start")
        .engine
        .settings();

    assert!(!view.update_check);
    assert!(view.clipboard_enabled);
}

async fn refusal(values: Value) -> String {
    let layers = Layers {
        policy: policy(values),
        ..Layers::default()
    };
    match start(layers, Arc::default()).await {
        Err(AppError::InvalidInput(reason)) => reason,
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(_) => panic!("started"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_policy_value_the_engine_refuses_refuses_the_start_and_names_the_policy() {
    for values in [
        json!({ "connections.per_job": 99 }),
        json!({ "connections.per_jobs": 4 }),
    ] {
        let reason = refusal(values.clone()).await;

        assert!(reason.contains(ORIGIN), "{values}: {reason}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_policy_is_checked_across_keys_with_the_values_around_it() {
    let layers = Layers {
        policy: policy(json!({ "retry.cap": "1m" })),
        flags: vec![("retry.base".into(), "2m".into())],
        ..Layers::default()
    };

    let refused = start(layers, Arc::default()).await;

    assert!(matches!(refused, Err(AppError::InvalidInput(_))), "refused");
}
