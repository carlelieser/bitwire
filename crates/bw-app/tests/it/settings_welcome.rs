//! `welcome.version`: the welcome flow last finished or skipped, 0 until
//! then, set like every key and lockable by the policy; a reset of every
//! setting leaves it (FEATURES F-5.1).

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup};
use bw_app::{AppError, Layers};
use bw_core::api::settings::{SettingLayer, SettingsPatch};
use bw_core::ports::ManagedPolicy;
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};

fn finished(version: u64) -> SettingsPatch {
    serde_json::from_value(json!({ "welcome.version": version })).expect("a settings patch")
}

fn version_of(fixture: &Fixture) -> Value {
    let view = serde_json::to_value(fixture.engine.settings()).expect("JSON");
    view["welcome.version"].clone()
}

#[tokio::test(start_paused = true)]
async fn a_new_data_folder_has_finished_no_welcome_flow() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    assert_eq!(version_of(&fixture), json!(0));
}

#[tokio::test(start_paused = true)]
async fn finishing_the_flow_is_stored_with_the_data_folder() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;

    let view = fixture.engine.patch_settings(&finished(1)).await;

    assert!(view.is_ok(), "the change was refused: {view:?}");
    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    assert_eq!(version_of(&restarted), json!(1));
}

#[tokio::test(start_paused = true)]
async fn a_policy_sets_the_flow_as_finished_and_locks_it() {
    let Value::Object(values) = json!({ "welcome.version": 1 }) else {
        unreachable!("an object");
    };
    let policy = ManagedPolicy {
        origin: "/etc/bitwire/policy.toml".to_owned(),
        values,
        ..ManagedPolicy::default()
    };
    let setup = Setup {
        layers: Layers {
            policy: Some(policy),
            ..Layers::default()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    assert_eq!(version_of(&fixture), json!(1));
    let source = &fixture.engine.settings().sources["welcome.version"];
    assert_eq!(source.layer, SettingLayer::Policy);
    let refused = fixture.engine.patch_settings(&finished(0)).await;
    assert!(matches!(refused, Err(AppError::Locked { .. })), "{refused:?}");
}

#[tokio::test(start_paused = true)]
async fn a_reset_of_every_setting_leaves_the_flow_finished() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    fixture.engine.patch_settings(&finished(1)).await.expect("patch");

    fixture.engine.reset_settings(None).await.expect("reset");

    assert_eq!(version_of(&fixture), json!(1));
    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    assert_eq!(version_of(&restarted), json!(1));
}

#[tokio::test(start_paused = true)]
async fn a_reset_naming_it_shows_the_flow_again() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture.engine.patch_settings(&finished(1)).await.expect("patch");

    let named = Some(vec!["welcome.version".to_owned()]);
    fixture.engine.reset_settings(named).await.expect("reset");

    assert_eq!(version_of(&fixture), json!(0));
}

#[tokio::test(start_paused = true)]
async fn every_version_from_zero_to_the_largest_is_taken() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    for version in [u64::from(u32::MAX), 1, 0] {
        let view = fixture.engine.patch_settings(&finished(version)).await;

        assert!(view.is_ok(), "{version} was refused: {view:?}");
        assert_eq!(version_of(&fixture), json!(version));
    }
}
