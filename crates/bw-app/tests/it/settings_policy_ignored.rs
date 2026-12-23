//! A policy key this build has no setting for is skipped and reported,
//! never a reason not to start (ARCHITECTURE §12.4).

mod support;

use std::sync::Arc;

use bw_app::Layers;
use bw_core::api::settings::{IgnoredReason, IgnoredSetting, SettingLayer};
use bw_core::ports::ManagedPolicy;
use serde_json::{Value, json};
use support::{Fixture, GatedProtocol, Setup};

const ORIGIN: &str = "/etc/bitwire/policy.toml";

fn layers(values: Value) -> Layers {
    let Value::Object(values) = values else {
        panic!("policy values are an object");
    };
    Layers {
        policy: Some(ManagedPolicy {
            origin: ORIGIN.to_owned(),
            values,
            ..ManagedPolicy::default()
        }),
        ..Layers::default()
    }
}

async fn start(layers: Layers) -> Fixture {
    let setup = Setup {
        layers,
        state: Arc::default(),
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::open())
        .await
        .expect("start")
}

#[tokio::test(start_paused = true)]
async fn keys_no_setting_has_are_skipped_listed_and_the_others_still_lock() {
    let policy = json!({
        "connections.per_job": 6,
        "remote.enabled": false,
        "telemetry.usage": false,
    });

    let view = start(layers(policy)).await.engine.settings();

    assert_eq!(view.connections_per_job, 6);
    assert_eq!(view.sources["connections.per_job"].layer, SettingLayer::Policy);
    let policy = view.policy.expect("a policy");
    assert_eq!(policy.origin, ORIGIN);
    let ignored = |key: &str| IgnoredSetting {
        key: key.to_owned(),
        layer: SettingLayer::Policy,
        reason: IgnoredReason::NoSuchSetting,
    };
    assert_eq!(
        policy.ignored_keys,
        vec![ignored("remote.enabled"), ignored("telemetry.usage")]
    );
}

#[tokio::test(start_paused = true)]
async fn a_policy_that_names_only_known_keys_lists_nothing_ignored() {
    let view = start(layers(json!({ "update.check": false })))
        .await
        .engine
        .settings();

    assert_eq!(view.policy.expect("a policy").ignored_keys, vec![]);
}

#[tokio::test(start_paused = true)]
async fn no_policy_reports_none() {
    let view = start(Layers::default()).await.engine.settings();

    assert_eq!(view.policy, None);
}
