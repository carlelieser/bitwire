//! `bitwire config show` and `get`.

use crate::support::{Running, Setup, pairs, schema};
use bw_core::api::settings::{KEYS_WITHOUT_DEFAULT, READ_ONLY_KEYS, SETTING_KINDS};
use serde_json::{Value, json};

#[tokio::test]
async fn the_engine_answers_every_key_of_the_kinds_table_and_no_other() {
    let server = Running::start(Setup::default()).await;

    let view = server.settings_get().await;

    let mut answered: Vec<&str> = view
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    answered.retain(|key| !["sources", "policy"].contains(key) && !READ_ONLY_KEYS.contains(key));
    answered.sort_unstable();
    let mut kinds: Vec<&str> = SETTING_KINDS.iter().map(|(key, _)| *key).collect();
    kinds.retain(|key| !KEYS_WITHOUT_DEFAULT.contains(key));
    kinds.sort_unstable();
    assert_eq!(answered, kinds, "only a key with no value may be left out");
}

#[tokio::test]
async fn show_prints_every_setting_with_its_value() {
    let server = Running::start(Setup::default()).await;

    let ran = server.bitwire(&["config", "show"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let shown = pairs(&ran.out);
    assert_eq!(shown["connections.per_job"], "8");
    assert_eq!(shown["storage.preallocate"], "auto");
    assert_eq!(shown["clipboard.enabled"], "false");
    assert_eq!(shown["limits.download"], "unlimited");
    assert_eq!(shown["proxy.manual.host"], "", "an unset value is empty");
    assert_eq!(shown["limits.presets"], "1MB,5MB,10MB");
    assert_eq!(shown["categories.user"], "[]");
    assert_eq!(shown.len(), SETTING_KINDS.len());
    assert!(!ran.out.contains("(default)"), "origins are for --effective");
}

#[tokio::test]
async fn effective_names_the_layer_of_each_value() {
    let server = Running::start(Setup::every_layer()).await;
    server.bitwire(&["config", "set", "retry.base", "2s"]).await;

    let ran = server.bitwire(&["config", "show", "--effective"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let line = |key: &str| {
        ran.out
            .lines()
            .find(|line| line.starts_with(key))
            .unwrap_or_else(|| panic!("no line for {key}"))
            .split_once("  (")
            .map(|(_, source)| source.trim_end_matches(')').to_owned())
            .expect("a source")
    };
    assert_eq!(line("connections.min_segment"), "default");
    assert_eq!(line("retry.cap"), format!("file: {}", server.config_file()));
    assert_eq!(line("retry.base"), "stored");
    assert_eq!(
        line("connections.global"),
        "environment: BITWIRE_CONNECTIONS_GLOBAL"
    );
    assert_eq!(line("connections.per_host"), "flag: --set");
    assert_eq!(
        line("connections.per_job"),
        format!("policy: {}", server.policy_file())
    );
    assert!(
        ran.out
            .contains(&format!("Managed policy: {}", server.policy_file())),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("Left out: remote.enabled from policy, this version has no such setting"),
        "{}",
        ran.out
    );
}

#[tokio::test]
async fn json_is_the_settings_get_result_with_or_without_effective() {
    let server = Running::start(Setup::every_layer()).await;

    let plain: Value = serde_json::from_str(&server.bitwire(&["config", "show", "--json"]).await.out)
        .expect("one JSON document");
    let effective = server.bitwire(&["config", "show", "--effective", "--json"]).await;

    assert_eq!(plain, server.settings_get().await);
    assert_eq!(
        serde_json::from_str::<Value>(&effective.out).expect("one JSON document"),
        plain
    );
    assert_eq!(
        schema::violations_of_result("settings.get", &plain),
        Vec::<String>::new()
    );
    assert_eq!(plain["connections.per_job"], 6);
    assert_eq!(
        plain["sources"]["connections.per_job"],
        json!({ "layer": "policy", "origin": server.policy_file() })
    );
    assert_eq!(plain["policy"]["ignoredKeys"][0]["key"], "remote.enabled");
}

#[test]
fn the_schema_check_finds_a_document_that_breaks_the_result_schema() {
    let broken = json!({ "connections.per_job": "six", "sources": {} });

    let found = schema::violations_of_result("settings.get", &broken);

    assert!(
        found.iter().any(|found| found.contains("connections.per_job")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|found| found.contains("retry.cap is missing")),
        "{found:?}"
    );
}

#[tokio::test]
async fn get_prints_the_value_alone() {
    let server = Running::start(Setup::every_layer()).await;

    let number = server.bitwire(&["config", "get", "connections.per_job"]).await;
    let list = server.bitwire(&["config", "get", "limits.presets"]).await;
    let tables = server.bitwire(&["config", "get", "categories.user"]).await;
    let json = server.bitwire(&["config", "get", "retry.cap", "--json"]).await;

    assert_eq!(number.out, "6\n");
    assert_eq!(list.out, "1MB,5MB,10MB\n");
    assert_eq!(tables.out, "[]\n");
    let document: Value = serde_json::from_str(&json.out).expect("one JSON document");
    assert_eq!(
        document,
        json!({ "key": "retry.cap", "value": "10m", "source": { "layer": "file", "origin": server.config_file() } })
    );
}
