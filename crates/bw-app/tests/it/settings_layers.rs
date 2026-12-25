//! `config.toml`, stored settings, `BITWIRE_*` variables, and `--set`
//! flags over the defaults, later wins (ARCHITECTURE §12.4).

use crate::support;

use std::path::PathBuf;
use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup};
use bw_app::{AppError, ConfigFile, Layers};
use bw_core::api::settings::{SettingLayer, SettingsPatch, SettingsView};
use bw_core::ports::{StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};

/// One key's value in each layer, lowest first: file, stored, variable, flag.
struct Ladder {
    key: &'static str,
    values: [Value; 4],
}

fn ladders() -> Vec<Ladder> {
    vec![
        Ladder {
            key: "connections.per_job",
            values: [json!(2), json!(3), json!(4), json!(5)],
        },
        Ladder {
            key: "update.check",
            values: [json!(false), json!(true), json!(false), json!(true)],
        },
        Ladder {
            key: "connections.min_segment",
            values: [json!("2MiB"), json!("3MiB"), json!("4MiB"), json!("5MiB")],
        },
        Ladder {
            key: "clipboard.extensions",
            values: [
                json!(["iso"]),
                json!(["zip"]),
                json!(["dmg", "exe"]),
                json!(["msi"]),
            ],
        },
        Ladder {
            key: "update.channel",
            values: [json!("beta"), json!("stable"), json!("beta"), json!("stable")],
        },
    ]
}

fn config_path() -> PathBuf {
    support::folder().join("config.toml")
}

fn file(values: Value) -> Option<ConfigFile> {
    let Value::Object(values) = values else {
        panic!("file values are an object");
    };
    Some(ConfigFile {
        path: config_path(),
        values,
        ..ConfigFile::default()
    })
}

fn variable(key: &str) -> String {
    format!("BITWIRE_{}", key.to_uppercase().replace('.', "_"))
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(text).collect::<Vec<_>>().join(","),
        other => other.to_string(),
    }
}

/// `ladder` with only its first `layers` layers present.
fn layered(ladder: &Ladder, layers: usize) -> (Layers, Option<String>) {
    let [in_file, stored, in_variable, in_flag] = &ladder.values;
    let mut result = Layers::default();
    if layers >= 1 {
        result.file = file(json!({ ladder.key: in_file }));
    }
    let stored = (layers >= 2).then(|| stored.to_string());
    if layers >= 3 {
        result.environment = vec![(variable(ladder.key), text(in_variable).into())];
    }
    if layers >= 4 {
        result.flags = vec![(ladder.key.to_owned(), text(in_flag))];
    }
    (result, stored)
}

async fn start(layers: Layers, stored: Option<(&str, String)>) -> Result<Fixture, AppError> {
    let state = Arc::new(MemoryState::default());
    if let Some((key, value)) = stored {
        let key = key.to_owned();
        state
            .commit(vec![StateWrite::PutSetting { key, value }])
            .await
            .expect("store");
    }
    let setup = Setup {
        state,
        layers,
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::open()).await
}

fn read(view: &SettingsView, key: &str) -> Value {
    serde_json::to_value(view).expect("serialize")[key].clone()
}

#[tokio::test(start_paused = true)]
async fn each_layer_wins_over_the_ones_below_it() {
    for ladder in ladders() {
        let default = read(
            &start(Layers::default(), None)
                .await
                .expect("start")
                .engine
                .settings(),
            ladder.key,
        );
        let expected = [
            &default,
            &ladder.values[0],
            &ladder.values[1],
            &ladder.values[2],
            &ladder.values[3],
        ];
        for (layers, expected) in expected.into_iter().enumerate() {
            let (with, stored) = layered(&ladder, layers);
            let stored = stored.map(|value| (ladder.key, value));
            let fixture = start(with, stored).await.expect("start");

            let value = read(&fixture.engine.settings(), ladder.key);

            assert_eq!(&value, expected, "{} with {layers} layers", ladder.key);
        }
    }
}

async fn refusal(layers: Layers) -> String {
    match start(layers, None).await {
        Err(AppError::InvalidInput(reason)) => reason,
        Err(AppError::InvalidConfigFile(refusal)) => refusal.to_string(),
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(_) => panic!("started"),
    }
}

#[tokio::test(start_paused = true)]
async fn an_invalid_value_in_any_layer_refuses_the_start_and_names_its_source() {
    let cases = [
        (
            Layers {
                file: file(json!({ "connections.per_job": 99 })),
                ..Layers::default()
            },
            "config.toml",
        ),
        (
            Layers {
                environment: vec![("BITWIRE_CONNECTIONS_PER_JOB".into(), "many".into())],
                ..Layers::default()
            },
            "BITWIRE_CONNECTIONS_PER_JOB",
        ),
        (
            Layers {
                flags: vec![("connections.per_job".into(), "0".into())],
                ..Layers::default()
            },
            "--set",
        ),
    ];

    for (layers, source) in cases {
        let reason = refusal(layers).await;

        assert!(reason.contains(source), "{reason}");
        assert!(reason.contains("connections.per_job"), "{reason}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_unknown_key_in_the_file_or_a_flag_refuses_the_start() {
    let in_file = Layers {
        file: file(json!({ "connections.per_jobs": 4 })),
        ..Layers::default()
    };
    let in_flag = Layers {
        flags: vec![("no.such_key".into(), "1".into())],
        ..Layers::default()
    };

    let reason = refusal(in_file).await;
    assert!(reason.starts_with("config.toml: "), "{reason}");
    assert!(
        reason.contains("connections.per_jobs is not a setting"),
        "{reason}"
    );
    let reason = refusal(in_flag).await;
    assert!(reason.contains("--set: no.such_key is not a setting"), "{reason}");
}

#[tokio::test(start_paused = true)]
async fn a_variable_that_names_no_setting_is_left_alone() {
    let layers = Layers {
        environment: vec![("BITWIRE_DATA_DIR".into(), "/elsewhere".into())],
        ..Layers::default()
    };

    assert!(start(layers, None).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn retry_bounds_are_checked_once_every_layer_applies() {
    let layers = Layers {
        file: file(json!({ "retry.base": "10m" })),
        flags: vec![("retry.cap".into(), "1h".into())],
        ..Layers::default()
    };

    let fixture = start(layers, None).await.expect("start");

    assert_eq!(fixture.engine.settings().retry_base, "10m");
}

fn per_job(count: u16) -> SettingsPatch {
    SettingsPatch {
        connections_per_job: Some(count),
        ..SettingsPatch::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_patch_to_a_key_a_variable_sets_is_refused_and_stores_nothing() {
    let state = Arc::new(MemoryState::default());
    let setup = Setup {
        state: Arc::clone(&state),
        layers: Layers {
            environment: vec![("BITWIRE_CONNECTIONS_PER_JOB".into(), "4".into())],
            ..Layers::default()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    let refused = fixture.engine.patch_settings(&per_job(2)).await;

    let Err(AppError::Locked { key, layer, origin }) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(key, "connections.per_job");
    assert_eq!(layer, SettingLayer::Environment);
    assert_eq!(origin, "BITWIRE_CONNECTIONS_PER_JOB");
    assert_eq!(fixture.engine.settings().connections_per_job, 4);
    assert_eq!(state.setting("connections.per_job").await.expect("read"), None);
}

#[tokio::test(start_paused = true)]
async fn a_patch_wins_over_the_file_and_a_reset_goes_back_to_it() {
    let layers = Layers {
        file: file(json!({ "connections.per_job": 2 })),
        flags: vec![("connections.global".into(), "10".into())],
        ..Layers::default()
    };
    let fixture = start(layers, None).await.expect("start");

    let patched = fixture.engine.patch_settings(&per_job(6)).await.expect("patch");
    let reset = fixture.engine.reset_settings(None).await.expect("reset");

    assert_eq!(patched.connections_per_job, 6);
    assert_eq!(reset.connections_per_job, 2, "the file's value");
    assert_eq!(reset.connections_global, 10, "the flag's value stays");
}
