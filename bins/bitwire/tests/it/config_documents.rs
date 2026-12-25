//! `config get --json` and `config set --json`: the CLI's own document,
//! one setting, held to `api/cli/config-entry.json` (ARCHITECTURE §10.2).

use serde_json::{Value, json};

use crate::support::schema::violations_of_cli;
use crate::support::{Running, Setup};

const SCHEMA: &str = "config-entry";

fn document(out: &str) -> Value {
    serde_json::from_str(out).expect("one JSON document")
}

#[tokio::test]
async fn get_documents_of_every_kind_hold_the_schema() {
    let server = Running::start(Setup::every_layer()).await;

    for key in [
        "connections.per_job",
        "retry.cap",
        "limits.download",
        "limits.presets",
        "categories.user",
        "clipboard.enabled",
        "proxy.manual.port",
    ] {
        let ran = server.bitwire(&["config", "get", key, "--json"]).await;

        assert_eq!(ran.code, 0, "{key}: {}", ran.err);
        assert_eq!(
            violations_of_cli(SCHEMA, &document(&ran.out)),
            Vec::<String>::new(),
            "{key}"
        );
    }
}

#[tokio::test]
async fn a_set_document_holds_the_schema() {
    let server = Running::start(Setup::default()).await;

    let ran = server
        .bitwire(&["config", "set", "limits.download", "5MB", "--json"])
        .await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let document = document(&ran.out);
    assert_eq!(document["source"], json!({ "layer": "stored" }));
    assert_eq!(violations_of_cli(SCHEMA, &document), Vec::<String>::new());
}

#[test]
fn the_schema_finds_a_document_that_breaks_it() {
    let broken = json!({ "key": 6, "value": 6, "source": { "layer": "nowhere" } });

    let found = violations_of_cli(SCHEMA, &broken);

    assert!(found.iter().any(|found| found.starts_with("$.key")), "{found:?}");
    assert!(
        found.iter().any(|found| found.starts_with("$.source.layer")),
        "{found:?}"
    );
    let missing = violations_of_cli(SCHEMA, &json!({ "key": "retry.cap" }));
    assert!(missing.contains(&"$: value is missing".to_owned()), "{missing:?}");
}

/// The OpenRPC schema `name`, its local references inlined.
fn component(root: &Value, name: &str) -> Value {
    inlined(root, &root["components"]["schemas"][name])
}

fn inlined(root: &Value, schema: &Value) -> Value {
    match schema {
        Value::Object(keywords) => match keywords.get("$ref").and_then(Value::as_str) {
            Some(reference) => {
                let name = reference.rsplit('/').next().expect("a name");
                component(root, name)
            }
            None => keywords
                .iter()
                .filter(|(keyword, _)| !["description", "title"].contains(&keyword.as_str()))
                .map(|(keyword, rule)| (keyword.clone(), inlined(root, rule)))
                .collect(),
        },
        Value::Array(items) => items.iter().map(|item| inlined(root, item)).collect(),
        other => other.clone(),
    }
}

#[test]
fn the_source_is_held_as_settings_get_holds_it() {
    let openrpc = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/bitwire-rpc.json"));
    let cli = concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/cli/config-entry.json");
    let cli = std::fs::read_to_string(cli).expect("the CLI schema");
    let (openrpc, cli): (Value, Value) = (
        serde_json::from_str(openrpc).expect("JSON"),
        serde_json::from_str(&cli).expect("JSON"),
    );

    assert_eq!(
        inlined(&cli, &cli["properties"]["source"]),
        component(&openrpc, "SettingSource")
    );
}
