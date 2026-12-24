//! Keys that must agree, when a layer's value disagrees with one the
//! policy fixes: the policy wins and the engine starts, unless the policy
//! disagrees with itself (ARCHITECTURE §12.4).

use crate::support;

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup};
use bw_app::{AppError, ConfigFile, Layers};
use bw_core::api::settings::{IgnoredReason, IgnoredSetting, SettingLayer, SettingsPatch};
use bw_core::ports::{ManagedPolicy, StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};

const ORIGIN: &str = "/etc/bitwire/policy.toml";
/// `retry.base` of the engine the test support starts.
const DEFAULT_BASE: &str = "1ms";

fn object(values: Value) -> serde_json::Map<String, Value> {
    let Value::Object(values) = values else {
        panic!("an object");
    };
    values
}

fn policy_of(values: Value) -> Option<ManagedPolicy> {
    Some(ManagedPolicy {
        origin: ORIGIN.to_owned(),
        values: object(values),
        ..ManagedPolicy::default()
    })
}

/// The config file's folder, which no refusal names.
const FILE_FOLDER: &str = "S3NT1NEL-settings";

fn file_of(values: Value) -> Option<ConfigFile> {
    Some(ConfigFile {
        path: support::folder().join(FILE_FOLDER).join("config.toml"),
        values: object(values),
        ..ConfigFile::default()
    })
}

fn cap_of_a_minute() -> Layers {
    Layers {
        policy: policy_of(json!({ "retry.cap": "1m" })),
        ..Layers::default()
    }
}

async fn start(layers: Layers, state: Arc<MemoryState>) -> Result<Fixture, AppError> {
    let setup = Setup {
        state,
        layers,
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::open()).await
}

fn ignored(key: &str, layer: SettingLayer) -> IgnoredSetting {
    IgnoredSetting {
        key: key.to_owned(),
        layer,
        reason: IgnoredReason::ConflictsWithPolicy,
    }
}

#[tokio::test(start_paused = true)]
async fn a_flag_that_disagrees_with_the_policy_is_dropped_and_listed_with_its_layer() {
    let layers = Layers {
        flags: vec![("retry.base".into(), "2m".into())],
        ..cap_of_a_minute()
    };

    let view = start(layers, Arc::default())
        .await
        .expect("starts")
        .engine
        .settings();

    assert_eq!(view.retry_cap, "1m");
    assert_eq!(view.retry_base, DEFAULT_BASE, "the flag is left out");
    assert_eq!(view.sources["retry.base"].layer, SettingLayer::Default);
    let listed = view.policy.expect("a policy").ignored_keys;
    assert_eq!(listed, vec![ignored("retry.base", SettingLayer::Flag)]);
}

#[tokio::test(start_paused = true)]
async fn the_topmost_layer_is_dropped_first_and_a_lower_one_that_agrees_stays() {
    let layers = Layers {
        file: file_of(json!({ "retry.base": "10s" })),
        flags: vec![("retry.base".into(), "2m".into())],
        ..cap_of_a_minute()
    };

    let view = start(layers, Arc::default())
        .await
        .expect("starts")
        .engine
        .settings();

    assert_eq!(view.retry_base, "10s");
    assert_eq!(view.sources["retry.base"].layer, SettingLayer::File);
    let listed = view.policy.expect("a policy").ignored_keys;
    assert_eq!(listed, vec![ignored("retry.base", SettingLayer::Flag)]);
}

#[tokio::test(start_paused = true)]
async fn a_stored_value_that_disagrees_with_the_policy_is_left_out_and_listed() {
    let state = Arc::new(MemoryState::default());
    state
        .commit(vec![StateWrite::PutSetting {
            key: "retry.base".to_owned(),
            value: "\"2m\"".to_owned(),
        }])
        .await
        .expect("store");

    let view = start(cap_of_a_minute(), state)
        .await
        .expect("starts")
        .engine
        .settings();

    assert_eq!(view.retry_base, DEFAULT_BASE);
    let listed = view.policy.expect("a policy").ignored_keys;
    assert_eq!(listed, vec![ignored("retry.base", SettingLayer::Stored)]);
}

#[tokio::test(start_paused = true)]
async fn a_policy_that_disagrees_with_itself_refuses_the_start_naming_its_origin_and_both_keys() {
    let layers = Layers {
        policy: policy_of(json!({ "retry.base": "2m", "retry.cap": "1m" })),
        ..Layers::default()
    };

    let refused = start(layers, Arc::default()).await;

    let Err(AppError::InvalidPolicy(reason)) = refused else {
        panic!("refused for another reason: {:?}", refused.map(|_| ()));
    };
    for named in [ORIGIN, "retry.base", "retry.cap"] {
        assert!(reason.contains(named), "{named}: {reason}");
    }
}

#[tokio::test(start_paused = true)]
async fn layers_that_disagree_without_a_policy_refuse_the_start_naming_both_keys_and_layers() {
    let layers = Layers {
        file: file_of(json!({ "retry.cap": "1m" })),
        flags: vec![("retry.base".into(), "2m".into())],
        ..Layers::default()
    };

    let refused = start(layers, Arc::default()).await;

    let Err(AppError::InvalidConfigFile(refusal)) = refused else {
        panic!("refused for another reason: {:?}", refused.map(|_| ()));
    };
    let reason = refusal.to_string();
    for named in ["retry.base", "retry.cap", "config.toml", "--set"] {
        assert!(reason.contains(named), "{named}: {reason}");
    }
    let folder = support::folder().display().to_string();
    assert!(
        !reason.contains(FILE_FOLDER),
        "the file is named by its path: {reason}"
    );
    assert!(
        !reason.contains(&folder),
        "the file is named by its path: {reason}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_patch_that_disagrees_with_the_policy_is_refused_naming_both_keys_and_the_policy() {
    let fixture = start(cap_of_a_minute(), Arc::default()).await.expect("starts");
    let patch = SettingsPatch {
        retry_base: Some("2m".to_owned()),
        ..SettingsPatch::default()
    };

    let refused = fixture.engine.patch_settings(&patch).await;

    let Err(AppError::InvalidInput(reason)) = refused else {
        panic!("refused for another reason: {refused:?}");
    };
    for named in ["retry.base", "retry.cap", ORIGIN] {
        assert!(reason.contains(named), "{named}: {reason}");
    }
    assert_eq!(fixture.engine.settings().retry_base, DEFAULT_BASE);
}
