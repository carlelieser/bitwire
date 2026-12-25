//! `engine.diagnostics` over the wire (FEATURES F-7.3): the same bytes for
//! the same state, changed settings shown by their key's kind, plugins by
//! id with nothing but their version and state, uptime on the engine's
//! clock, and a result whose free texts are a closed list.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{ConfigFile, Layers};
use bw_core::ports::ManagedPolicy;
use bw_testkit::fakes::MemoryStorage;
use serde_json::{Map, Value, json};

use crate::support::{Peer, TOKEN, URL, folder};

mod listed;
mod strings;

use listed::Listed;

fn object(value: Value) -> Map<String, Value> {
    let Value::Object(map) = value else {
        unreachable!("an object");
    };
    map
}

/// A file and a policy that change five settings, one of each kind.
fn changed_layers() -> Layers {
    let elsewhere = folder().join("elsewhere").display().to_string();
    let values = json!({
        "connections.per_job": 16,
        "storage.default_dir": elsewhere,
        "update.channel": "beta",
        "tls.insecure_hosts": ["nas.local", "10.0.0.2"],
    });
    let file = ConfigFile {
        path: PathBuf::from("config.toml"),
        values: object(values),
        ..ConfigFile::default()
    };
    let policy = ManagedPolicy {
        origin: "policy.toml".to_owned(),
        values: object(json!({ "connections.global": 32 })),
        ..ManagedPolicy::default()
    };
    Layers {
        file: Some(file),
        policy: Some(policy),
        ..Layers::default()
    }
}

async fn report(peer: &mut Peer) -> String {
    let report = peer.ok("engine.diagnostics", json!(null)).await;
    serde_json::to_string(&report).expect("serializes")
}

/// The reply as the wire carries it, each object's keys sorted by name.
const EXPECTED: &str = concat!(
    r#"{"changedSettings":["#,
    r#"{"key":"connections.per_job","shown":"value","value":16},"#,
    r#"{"key":"connections.global","shown":"value","value":32},"#,
    r#"{"key":"storage.default_dir","shown":"changed"},"#,
    r#"{"key":"update.channel","shown":"value","value":"beta"},"#,
    r#"{"count":2,"key":"tls.insecure_hosts","shown":"count"}"#,
    r#"],"counts":{"byState":[{"count":2,"state":"paused"}],"categories":8,"queues":1},"#,
    r#""engine":{"schemaVersion":28,"uptimeSeconds":0,"version":"9.9.9"},"#,
    r#""plugins":[],"warnings":[],"warningsDropped":0}"#,
);

#[tokio::test(start_paused = true)]
async fn the_same_state_gives_the_same_bytes_with_each_setting_shown_by_its_kind() {
    let mut peer = Peer::ready_with(MemoryStorage::default(), changed_layers()).await;
    let paused = json!({ "inputs": [URL, "https://example.com/b.iso"], "options": { "start": "paused" } });
    peer.ok("job.add", paused).await;

    let first = report(&mut peer).await;
    let second = report(&mut peer).await;

    assert_eq!(first, EXPECTED);
    assert_eq!(second, first);
    for kept_out in [TOKEN, "example.com", "file.bin", "elsewhere", "nas.local"] {
        assert!(!first.contains(kept_out), "the report holds {kept_out}");
    }
}

#[tokio::test(start_paused = true)]
async fn plugins_are_listed_by_id_with_their_version_and_state_alone() {
    let mut peer = Peer::ready_with_plugins(Arc::new(Listed::default())).await;

    let report = peer.ok("engine.diagnostics", json!(null)).await;

    let expected = json!([
        { "id": "dev.example.first", "version": "1.2.0", "isEnabled": false },
        { "id": "dev.example.second", "version": "0.3.1", "isEnabled": true },
    ]);
    assert_eq!(report["plugins"], expected);
    let text = report.to_string();
    for kept_out in listed::KEPT_OUT {
        assert!(!text.contains(kept_out), "the report holds {kept_out}");
    }
}

#[tokio::test(start_paused = true)]
async fn uptime_is_read_from_the_engine_clock() {
    let mut peer = Peer::ready().await;

    tokio::time::advance(Duration::from_secs(90)).await;
    let report = peer.ok("engine.diagnostics", json!(null)).await;

    assert_eq!(report["engine"]["uptimeSeconds"], 90);
}

#[test]
fn the_only_free_texts_are_the_version_keys_values_plugins_and_warnings() {
    let mut found = strings::free_texts("engine.diagnostics");
    found.sort();

    let expected = [
        "changedSettings[].key",
        "changedSettings[].value",
        "engine.version",
        "plugins[].id",
        "plugins[].version",
        "warnings[]",
    ];
    assert_eq!(found, expected);
}
