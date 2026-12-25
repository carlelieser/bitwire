//! `tls.insecure_hosts`: checked like every key, settable from every layer
//! with its layer reported, and carried by each request as it was when the
//! attempt began.

use std::path::PathBuf;

use crate::support::{Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, AppError, ConfigFile, Layers};
use bw_core::api::settings::{SettingLayer, SettingSource, SettingsPatch, SettingsView};
use bw_core::locator::Locator;
use bw_core::request::RequestOptions;
use serde_json::{Map, json};

const KEY: &str = "tls.insecure_hosts";
const VARIABLE: &str = "BITWIRE_TLS_INSECURE_HOSTS";

fn listing(hosts: &[&str]) -> SettingsPatch {
    SettingsPatch {
        insecure_hosts: Some(hosts.iter().map(|host| (*host).to_owned()).collect()),
        ..SettingsPatch::default()
    }
}

fn listed(requests: &[RequestOptions]) -> Vec<Vec<String>> {
    requests
        .iter()
        .map(|options| options.insecure_hosts.names().map(str::to_owned).collect())
        .collect()
}

async fn start(layers: Layers) -> Result<Fixture, AppError> {
    let setup = Setup {
        layers,
        ..Setup::default()
    };
    Fixture::try_start_with(setup, GatedProtocol::open()).await
}

fn source(view: &SettingsView) -> SettingSource {
    view.sources[KEY].clone()
}

#[tokio::test(start_paused = true)]
async fn the_list_is_empty_by_default_and_reported_with_its_layer() {
    let fixture = start(Layers::default()).await.expect("start");

    let view = fixture.engine.settings();

    assert!(view.tls.insecure_hosts.is_empty());
    assert_eq!(serde_json::to_value(&view).expect("serialize")[KEY], json!([]));
    assert_eq!(source(&view).layer, SettingLayer::Default);
}

#[tokio::test(start_paused = true)]
async fn a_stored_list_is_kept_in_canonical_form() {
    let fixture = start(Layers::default()).await.expect("start");

    let view = fixture
        .engine
        .patch_settings(&listing(&["NAS.Local", "10.0.0.2", "nas.local"]))
        .await
        .expect("patch");

    assert_eq!(view.tls.insecure_hosts, ["10.0.0.2", "nas.local"]);
    assert_eq!(source(&view).layer, SettingLayer::Stored);
}

#[tokio::test(start_paused = true)]
async fn a_malformed_entry_is_refused_and_changes_nothing() {
    let fixture = start(Layers::default()).await.expect("start");
    fixture
        .engine
        .patch_settings(&listing(&["nas.local"]))
        .await
        .expect("patch");

    let refusals = [
        (
            listing(&["ok.example", "*.example.com"]),
            "tls.insecure_hosts entry 2 is a wildcard; list each host name",
        ),
        (
            listing(&["example.com:8443"]),
            "tls.insecure_hosts entry 1 is not a host name alone, without a scheme, port, or path",
        ),
        (
            listing(&["192.168.0.0/16"]),
            "tls.insecure_hosts entry 1 is not a host name alone, without a scheme, port, or path",
        ),
        (listing(&[""]), "tls.insecure_hosts entry 1 is empty"),
    ];
    for (patch, expected) in refusals {
        let error = fixture.engine.patch_settings(&patch).await.expect_err("refused");
        let AppError::InvalidInput(reason) = error else {
            panic!("refused for another reason: {error}");
        };
        assert_eq!(reason, expected);
    }

    assert_eq!(fixture.engine.settings().tls.insecure_hosts, ["nas.local"]);
}

#[tokio::test(start_paused = true)]
async fn a_list_that_is_not_a_list_of_names_is_refused_in_the_file() {
    let mut values = Map::new();
    values.insert(KEY.to_owned(), json!("nas.local"));
    let path = PathBuf::from("/etc/bitwire/config.toml");
    let layers = Layers {
        file: Some(ConfigFile {
            path,
            values,
            ..ConfigFile::default()
        }),
        ..Layers::default()
    };

    let Err(AppError::InvalidConfigFile(refusal)) = start(layers).await else {
        panic!("a text value is not a list");
    };

    assert_eq!(refusal.message, "tls.insecure_hosts must be a list of host names");
}

#[tokio::test(start_paused = true)]
async fn a_variable_sets_a_comma_separated_list_that_the_window_cannot_change() {
    let layers = Layers {
        environment: vec![(VARIABLE.to_owned(), "nas.local, 10.0.0.2".into())],
        ..Layers::default()
    };
    let fixture = start(layers).await.expect("start");

    let view = fixture.engine.settings();
    let refused = fixture.engine.patch_settings(&listing(&[])).await;

    assert_eq!(view.tls.insecure_hosts, ["10.0.0.2", "nas.local"]);
    assert_eq!(
        source(&view),
        SettingSource {
            layer: SettingLayer::Environment,
            origin: Some(VARIABLE.to_owned()),
        }
    );
    let Err(AppError::Locked { key, layer, origin }) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(
        (key.as_str(), layer, origin.as_str()),
        (KEY, SettingLayer::Environment, VARIABLE)
    );
}

#[tokio::test(start_paused = true)]
async fn an_empty_flag_clears_the_list_from_the_file() {
    let mut values = Map::new();
    values.insert(KEY.to_owned(), json!(["nas.local"]));
    let layers = Layers {
        file: Some(ConfigFile {
            path: PathBuf::from("/etc/bitwire/config.toml"),
            values,
            ..ConfigFile::default()
        }),
        flags: vec![(KEY.to_owned(), String::new())],
        ..Layers::default()
    };

    let view = start(layers).await.expect("start").engine.settings();

    assert!(view.tls.insecure_hosts.is_empty());
    assert_eq!(source(&view).layer, SettingLayer::Flag);
}

#[tokio::test(start_paused = true)]
async fn a_changed_list_applies_from_the_next_attempt() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    fixture
        .engine
        .patch_settings(&listing(&["example.com"]))
        .await
        .expect("patch");
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    let probe_and_open = fixture.protocol.requested(2).await;

    fixture.engine.patch_settings(&listing(&[])).await.expect("patch");
    fixture.engine.pause(id).await.expect("pause");
    let first_attempt = fixture.protocol.requested(probe_and_open.len()).await;
    fixture.engine.resume(id).await.expect("resume");
    let both = fixture.protocol.requested(first_attempt.len() + 2).await;

    let example = vec!["example.com".to_owned()];
    assert_eq!(listed(&probe_and_open), [example.clone(), example.clone()]);
    assert!(listed(&first_attempt).iter().all(|hosts| *hosts == example));
    let second_attempt = &both[first_attempt.len()..];
    assert_eq!(listed(second_attempt)[..2], [Vec::<String>::new(), Vec::new()]);
}
