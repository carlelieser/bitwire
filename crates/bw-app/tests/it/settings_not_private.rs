//! A settings file others may read that could not be made private: read
//! all the same, and listed once in `startWarnings` with its path in full
//! and the system's reason as typed data (A-167, P-139).

use crate::support::{Fixture, GatedProtocol, Setup, folder};
use bw_app::{ConfigFile, Layers, NotPrivate};
use bw_core::api::settings::{SettingsView, StartWarning};
use serde_json::{Map, Value, json};

async fn started_with(not_private: Option<NotPrivate>) -> SettingsView {
    let Value::Object(values) = json!({ "connections.per_job": 3 }) else {
        panic!("an object");
    };
    let layers = Layers {
        file: Some(ConfigFile {
            path: folder().join("config.toml"),
            values,
            not_private,
            ..ConfigFile::default()
        }),
        ..Layers::default()
    };
    let setup = Setup {
        layers,
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    fixture.engine.settings()
}

#[tokio::test(start_paused = true)]
async fn a_settings_file_others_may_read_is_read_and_warned_of_by_its_path_and_reason() {
    let reason = Some("permission denied".to_owned());

    let view = started_with(Some(NotPrivate {
        reason: reason.clone(),
    }))
    .await;

    assert_eq!(view.connections.per_job, 3);
    assert_eq!(
        view.start_warnings,
        [StartWarning::ConfigNotPrivate {
            path: folder().join("config.toml").display().to_string(),
            reason,
        }]
    );
}

#[tokio::test(start_paused = true)]
async fn a_private_settings_file_gives_no_warning() {
    let view = started_with(None).await;

    assert_eq!(view.start_warnings, []);
}

#[test]
fn the_warning_without_a_reason_carries_none_on_the_wire() {
    let warning = StartWarning::ConfigNotPrivate {
        path: "/home/me/.config/bitwire/config.toml".to_owned(),
        reason: None,
    };

    let wire = serde_json::to_value(&warning).expect("encodes");

    let mut expected = Map::new();
    expected.insert("kind".to_owned(), json!("config_not_private"));
    expected.insert("path".to_owned(), json!("/home/me/.config/bitwire/config.toml"));
    assert_eq!(wire, Value::Object(expected));
}
