//! `telemetry.crash_reports` (ARCHITECTURE §12.4, FEATURES F-7.3): off by
//! default, set from any layer and locked by a policy like every key, and
//! told to the process running the engine. `telemetry.usage` is not a
//! setting until Bitwire has somewhere to send statistics.

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup};
use bw_app::{AppError, Layers};
use bw_core::api::settings::{SettingLayer, SettingsPatch};
use bw_core::ports::ManagedPolicy;
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};

const KEY: &str = "telemetry.crash_reports";

fn keeping(is_on: bool) -> SettingsPatch {
    SettingsPatch {
        crash_reports: Some(is_on),
        ..SettingsPatch::default()
    }
}

fn view_json(fixture: &Fixture) -> Value {
    serde_json::to_value(fixture.engine.settings()).expect("the view serializes")
}

#[tokio::test(start_paused = true)]
async fn crash_reports_are_off_by_default_and_usage_statistics_are_no_setting() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let view = view_json(&fixture);

    assert_eq!(view[KEY], false);
    assert_eq!(view["sources"][KEY]["layer"], "default");
    assert_eq!(view.get("telemetry.usage"), None);
    assert_eq!(view["sources"].get("telemetry.usage"), None);
    assert!(!*fixture.engine.crash_reports().borrow());
    let reset = fixture
        .engine
        .reset_settings(Some(vec!["telemetry.usage".to_owned()]))
        .await;
    assert!(
        matches!(&reset, Err(AppError::InvalidInput(reason)) if reason == "telemetry.usage is not a setting"),
        "{reset:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_patch_turns_them_on_for_good_and_tells_the_engines_process() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let told = fixture.engine.crash_reports();

    let view = fixture.engine.patch_settings(&keeping(true)).await;

    assert_eq!(
        view.as_ref().map(|view| view.telemetry.crash_reports).ok(),
        Some(true)
    );
    assert!(*told.borrow(), "told at the patch");
    let reset = fixture.engine.reset_settings(Some(vec![KEY.to_owned()])).await;
    assert_eq!(reset.map(|view| view.telemetry.crash_reports).ok(), Some(false));
    assert!(!*told.borrow(), "told at the reset");
    fixture
        .engine
        .patch_settings(&keeping(true))
        .await
        .expect("patch");
    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    assert!(restarted.engine.settings().telemetry.crash_reports, "stored");
    assert!(*restarted.engine.crash_reports().borrow(), "told at the start");
}

/// The engine's layers with a policy that sets `telemetry.crash_reports`.
fn locked(is_on: bool) -> Layers {
    let Value::Object(values) = json!({ KEY: is_on }) else {
        unreachable!("an object");
    };
    Layers {
        policy: Some(ManagedPolicy {
            origin: "/etc/bitwire/policy.toml".to_owned(),
            values,
            ..ManagedPolicy::default()
        }),
        ..Layers::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_policy_locks_them() {
    let setup = Setup {
        layers: locked(true),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    let refused = fixture.engine.patch_settings(&keeping(false)).await;

    let view = fixture.engine.settings();
    assert!(view.telemetry.crash_reports);
    assert_eq!(view.sources[KEY].layer, SettingLayer::Policy);
    assert!(matches!(refused, Err(AppError::Locked { .. })), "{refused:?}");
    assert!(*fixture.engine.crash_reports().borrow());
}

#[tokio::test(start_paused = true)]
async fn a_policy_that_locks_them_off_overrides_a_stored_choice() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    fixture
        .engine
        .patch_settings(&keeping(true))
        .await
        .expect("patch");
    drop(fixture);
    let setup = Setup {
        state,
        layers: locked(false),
        ..Setup::default()
    };

    let locked_off = Fixture::start_with(setup, GatedProtocol::open()).await;

    let view = locked_off.engine.settings();
    assert!(!view.telemetry.crash_reports);
    assert_eq!(view.sources[KEY].layer, SettingLayer::Policy);
    assert!(!*locked_off.engine.crash_reports().borrow(), "told at the start");
}
