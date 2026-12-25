//! `settings.get` says which layer each value comes from (ARCHITECTURE §12.4).

use crate::support;

use crate::support::{Fixture, GatedProtocol, Setup};
use bw_app::{ConfigFile, Layers};
use bw_core::api::settings::{READ_ONLY_KEYS, SettingLayer, SettingSource, SettingsPatch, SettingsView};
use serde_json::{Value, json};

const FILE_KEY: &str = "retry.cap";
const STORED_KEY: &str = "connections.per_host";
const VARIABLE_KEY: &str = "connections.per_job";
const FLAG_KEY: &str = "update.check";

fn layers() -> Layers {
    let Value::Object(values) = json!({ FILE_KEY: "10m" }) else {
        unreachable!("an object");
    };
    Layers {
        file: Some(ConfigFile {
            path: support::folder().join("config.toml"),
            values,
            ..ConfigFile::default()
        }),
        environment: vec![("BITWIRE_CONNECTIONS_PER_JOB".into(), "4".into())],
        flags: vec![(FLAG_KEY.into(), "false".into())],
        ..Layers::default()
    }
}

async fn start() -> Fixture {
    let setup = Setup {
        layers: layers(),
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::open())
        .await
        .expect("start")
}

fn source(view: &SettingsView, key: &str) -> SettingSource {
    view.sources[key].clone()
}

fn from(layer: SettingLayer, origin: Option<&str>) -> SettingSource {
    SettingSource {
        layer,
        origin: origin.map(str::to_owned),
    }
}

#[tokio::test(start_paused = true)]
async fn every_setting_names_the_layer_that_holds_its_value() {
    let fixture = start().await;
    let patch = SettingsPatch {
        connections_per_host: Some(20),
        // So every optional key is in the view.
        download_limit: Some(Some("5MB".to_owned())),
        proxy_host: Some(Some("proxy.example".to_owned())),
        proxy_port: Some(Some(3128)),
        proxy_user: Some(Some("person".to_owned())),
        ..SettingsPatch::default()
    };

    let view = fixture.engine.patch_settings(&patch).await.expect("patch");

    let file = support::folder().join("config.toml").display().to_string();
    assert_eq!(source(&view, FILE_KEY), from(SettingLayer::File, Some(&file)));
    assert_eq!(source(&view, STORED_KEY), from(SettingLayer::Stored, None));
    let variable = from(SettingLayer::Environment, Some("BITWIRE_CONNECTIONS_PER_JOB"));
    assert_eq!(source(&view, VARIABLE_KEY), variable);
    assert_eq!(source(&view, FLAG_KEY), from(SettingLayer::Flag, Some("--set")));
    assert_eq!(
        source(&view, "storage.preallocate"),
        from(SettingLayer::Default, None)
    );
    let Value::Object(shown) = serde_json::to_value(&view).expect("serializes") else {
        unreachable!("an object");
    };
    let is_setting = |key: &&String| *key != "sources" && !READ_ONLY_KEYS.contains(&key.as_str());
    let keys: Vec<&String> = shown.keys().filter(is_setting).collect();
    let sourced: Vec<&String> = view.sources.keys().collect();
    assert_eq!(sourced, keys, "one entry per setting");
}

#[tokio::test(start_paused = true)]
async fn resetting_a_stored_value_gives_it_back_to_the_layer_below() {
    let fixture = start().await;
    let patch = SettingsPatch {
        retry_cap: Some("20m".to_owned()),
        ..SettingsPatch::default()
    };
    let patched = fixture.engine.patch_settings(&patch).await.expect("patch");
    assert_eq!(source(&patched, FILE_KEY).layer, SettingLayer::Stored);

    let reset = fixture
        .engine
        .reset_settings(Some(vec![FILE_KEY.to_owned()]))
        .await
        .expect("reset");

    assert_eq!(source(&reset, FILE_KEY).layer, SettingLayer::File);
}
