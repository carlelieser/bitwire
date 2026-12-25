//! The kind a refused pair of keys carries: a write that breaks a pair is
//! the person's input whatever layer holds the other value, and the file
//! is blamed only when the engine starts (ARCHITECTURE §12.4).

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup, folder};
use bw_app::{AppError, ConfigFile, Layers};
use bw_core::api::settings::SettingsPatch;
use bw_core::ports::ManagedPolicy;
use bw_testkit::fakes::MemoryState;
use serde_json::{Map, Value, json};

const READ: &str = "connections.read_timeout";
const STALL: &str = "connections.stall_after";

fn object(values: Value) -> Map<String, Value> {
    let Value::Object(values) = values else {
        panic!("an object");
    };
    values
}

fn file_of(values: Value) -> Layers {
    Layers {
        file: Some(ConfigFile {
            path: folder().join("config.toml"),
            values: object(values),
            ..ConfigFile::default()
        }),
        ..Layers::default()
    }
}

fn policy_of(values: Value) -> Layers {
    Layers {
        policy: Some(ManagedPolicy {
            origin: "/etc/bitwire/policy.toml".to_owned(),
            values: object(values),
            ..ManagedPolicy::default()
        }),
        ..Layers::default()
    }
}

async fn start(layers: Layers) -> Result<Fixture, AppError> {
    let setup = Setup {
        state: Arc::new(MemoryState::default()),
        layers,
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::open()).await
}

fn stall_of_20_seconds() -> SettingsPatch {
    SettingsPatch {
        stall_after: Some("20s".to_owned()),
        ..SettingsPatch::default()
    }
}

fn names_both_timeouts(reason: &str) {
    for key in [READ, STALL] {
        assert!(reason.contains(key), "{key}: {reason}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_patch_that_disagrees_with_a_valid_file_value_is_invalid_input() {
    let fixture = start(file_of(json!({ READ: "15s" }))).await.expect("start");

    let refused = fixture.engine.patch_settings(&stall_of_20_seconds()).await;

    let Err(AppError::InvalidInput(reason)) = refused else {
        panic!("not refused as invalid input: {refused:?}");
    };
    names_both_timeouts(&reason);
}

#[tokio::test(start_paused = true)]
async fn a_pair_that_disagrees_in_the_file_refuses_the_start_as_the_file() {
    let layers = file_of(json!({ READ: "15s", STALL: "20s" }));

    let refused = start(layers).await;

    let Err(AppError::InvalidConfigFile(refusal)) = refused else {
        panic!("not refused as the file: {:?}", refused.map(|_| ()));
    };
    names_both_timeouts(&refusal.to_string());
}

#[tokio::test(start_paused = true)]
async fn a_patch_that_disagrees_with_a_policy_value_keeps_its_kind() {
    let fixture = start(policy_of(json!({ READ: "15s" }))).await.expect("start");

    let refused = fixture.engine.patch_settings(&stall_of_20_seconds()).await;

    let Err(AppError::InvalidInput(reason)) = refused else {
        panic!("not refused as invalid input: {refused:?}");
    };
    names_both_timeouts(&reason);
}
