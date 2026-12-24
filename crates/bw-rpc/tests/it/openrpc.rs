//! `api/bitwire-rpc.json` must match the server's methods; clients and the
//! CLI's command table are generated from it. Run this test with
//! `BITWIRE_BLESS=1` to rewrite it after changing a method.

use std::path::PathBuf;

use serde_json::Value;

fn committed_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/bitwire-rpc.json")
}

#[test]
fn the_committed_document_is_current() {
    let generated = bw_rpc::openrpc_document();
    let path = committed_path();
    if std::env::var_os("BITWIRE_BLESS").is_some() {
        let text = serde_json::to_string_pretty(&generated).expect("serializes") + "\n";
        std::fs::create_dir_all(path.parent().expect("api folder")).expect("create api folder");
        std::fs::write(&path, text).expect("write the document");
    }
    let text = std::fs::read_to_string(&path).expect("api/bitwire-rpc.json exists");
    let committed: Value = serde_json::from_str(&text).expect("valid JSON");
    assert!(
        committed == generated,
        "api/bitwire-rpc.json is stale; rerun the bw-rpc openrpc test with BITWIRE_BLESS=1"
    );
}

#[test]
fn every_method_names_its_scope_and_result() {
    let document = bw_rpc::openrpc_document();
    let methods = document["methods"].as_array().expect("methods");

    assert!(methods.iter().any(|method| method["name"] == "job.add"));
    assert_eq!(
        document["x-notifications"]
            .as_array()
            .expect("notifications")
            .len(),
        10
    );
    for method in methods {
        assert!(method["x-scope"].is_string(), "{} has no scope", method["name"]);
        assert!(
            method["result"]["schema"].is_object(),
            "{} has no result",
            method["name"]
        );
    }
}

/// Every `$ref` under `value`, resolved against the document, with the
/// names of the schemas it reached.
fn reached(document: &Value, value: &Value, seen: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(target)) = map.get("$ref") {
                let name = target
                    .strip_prefix("#/components/schemas/")
                    .unwrap_or_else(|| panic!("{target} is not a shared schema"));
                if seen.iter().any(|known| known == name) {
                    return;
                }
                seen.push(name.to_owned());
                let schema = &document["components"]["schemas"][name];
                assert!(schema.is_object(), "{target} does not resolve");
                reached(document, schema, seen);
            }
            map.values().for_each(|child| reached(document, child, seen));
        }
        Value::Array(items) => items.iter().for_each(|child| reached(document, child, seen)),
        _ => {}
    }
}

#[test]
fn the_error_shape_is_described_and_resolves() {
    let document: Value =
        serde_json::from_str(&std::fs::read_to_string(committed_path()).expect("read")).expect("valid JSON");
    let mut seen = Vec::new();

    reached(&document, &document["x-error"], &mut seen);

    for name in [
        "RpcError",
        "ErrorData",
        "ErrorKind",
        "ErrorCause",
        "JobErrorKind",
        "FailureDetail",
        "StorageErrorKind",
        "ErrorField",
    ] {
        assert!(
            seen.iter().any(|found| found == name),
            "x-error does not reach {name}: {seen:?}"
        );
    }
    let error = &document["components"]["schemas"]["RpcError"];
    assert_eq!(error["required"], serde_json::json!(["code", "message"]));
}

/// Every value the document offers a client as a sample or a fallback.
fn samples<'a>(value: &'a Value, found: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if matches!(key.as_str(), "default" | "example" | "examples") {
                    found.push(child);
                }
                samples(child, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|child| samples(child, found)),
        _ => {}
    }
}

#[test]
fn no_sample_or_default_value_holds_a_request_option() {
    let document = bw_rpc::openrpc_document();
    let mut found = Vec::new();

    samples(&document, &mut found);

    for sample in found {
        let text = sample.to_string();
        for option in ["cookies", "headers", "userAgent", "referrer"] {
            assert!(!text.contains(option), "a sample holds {option}: {text}");
        }
    }
    let secret = &document["components"]["schemas"]["Secret"];
    assert_eq!(secret["type"], "string");
    assert!(secret.get("default").is_none() && secret.get("examples").is_none());
}

/// Every object schema under `value` that names its properties, with where
/// it is, without following a `$ref`.
fn objects<'a>(value: &'a Value, place: &str, found: &mut Vec<(String, &'a Value)>) {
    match value {
        Value::Object(map) => {
            if map.contains_key("properties") {
                found.push((place.to_owned(), value));
            }
            for (key, child) in map {
                objects(child, &format!("{place}.{key}"), found);
            }
        }
        Value::Array(items) => items.iter().for_each(|child| objects(child, place, found)),
        _ => {}
    }
}

#[test]
fn every_object_a_method_takes_refuses_a_field_it_does_not_know() {
    let document = bw_rpc::openrpc_document();
    let mut schemas = Vec::new();
    let mut found = Vec::new();
    for method in document["methods"].as_array().expect("methods") {
        let name = method["name"].as_str().expect("a name");
        for param in method["params"].as_array().expect("params") {
            reached(&document, &param["schema"], &mut schemas);
            objects(&param["schema"], name, &mut found);
        }
    }
    for name in &schemas {
        objects(&document["components"]["schemas"][name], name, &mut found);
    }

    let open: Vec<_> = found
        .iter()
        .filter(|(_, schema)| schema["additionalProperties"] != Value::Bool(false))
        .map(|(place, _)| place.as_str())
        .collect();
    assert!(!found.is_empty());
    let unexpected: Vec<_> = open
        .iter()
        .filter(|place| {
            !OPEN_TO_UNKNOWN_FIELDS
                .iter()
                .any(|(name, _)| place.starts_with(name))
        })
        .collect();
    assert!(unexpected.is_empty(), "these take unknown fields: {unexpected:?}");
}

/// The objects that ignore a field they do not know, and why.
const OPEN_TO_UNKNOWN_FIELDS: [(&str, &str); 1] =
    [("ClientInfo", "the handshake must greet clients of any version")];

#[test]
fn only_api_hello_s_client_ignores_a_field_it_does_not_know() {
    let names: Vec<_> = OPEN_TO_UNKNOWN_FIELDS.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["ClientInfo"]);
    let document = bw_rpc::openrpc_document();
    assert_eq!(
        document["components"]["schemas"]["ClientInfo"]["additionalProperties"],
        Value::Bool(true)
    );
}
