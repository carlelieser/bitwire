//! What `bitwire config` prints. A list is comma-separated, a table list
//! is JSON, and no limit reads `unlimited`; the `--json` documents keep
//! the engine's types, with `null` for no limit.

use bw_core::api::settings::{
    IgnoredReason, SETTING_KINDS, SettingKind, SettingLayer, SettingSource, kind_of,
};
use serde_json::{Value, json};

use super::view::Settings;

pub fn text_of(key: &str, value: &Value) -> String {
    match value {
        Value::Array(_) if kind_of(key) == Some(SettingKind::Json) => value.to_string(),
        Value::Null => "unlimited".to_owned(),
        Value::String(text) => text.clone(),
        Value::Array(items) if items.iter().all(Value::is_string) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(","),
        other => other.to_string(),
    }
}

pub fn layer_name(layer: SettingLayer) -> &'static str {
    match layer {
        SettingLayer::Default => "default",
        SettingLayer::File => "file",
        SettingLayer::Stored => "stored",
        SettingLayer::Environment => "environment",
        SettingLayer::Flag => "flag",
        SettingLayer::Policy => "policy",
    }
}

fn source_text(source: &SettingSource) -> String {
    match &source.origin {
        Some(origin) => format!("{}: {origin}", layer_name(source.layer)),
        None => layer_name(source.layer).to_owned(),
    }
}

/// `key = value` for each of `keys`, aligned, with the layer of the value
/// when `has_sources`.
pub fn lines(settings: &Settings, keys: &[String], has_sources: bool) -> String {
    let width = keys.iter().map(String::len).max().unwrap_or(0);
    keys.iter()
        .map(|key| {
            let value = text_of(key, settings.value(key));
            if has_sources {
                let source = source_text(&settings.source(key));
                format!("{key:width$} = {value}  ({source})")
            } else {
                format!("{key:width$} = {value}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn show_text(settings: &Settings, is_effective: bool) -> String {
    let keys: Vec<String> = SETTING_KINDS.iter().map(|(key, _)| (*key).to_owned()).collect();
    let mut text = lines(settings, &keys, is_effective);
    if let Some(policy) = settings.policy.as_ref().filter(|_| is_effective) {
        text.push_str(&format!("\n\nManaged policy: {}", policy.origin));
        for ignored in &policy.ignored_keys {
            let layer = layer_name(ignored.layer);
            let reason = ignored_reason(ignored.reason);
            text.push_str(&format!("\nLeft out: {} from {layer}, {reason}", ignored.key));
        }
    }
    text
}

fn ignored_reason(reason: IgnoredReason) -> &'static str {
    match reason {
        IgnoredReason::NoSuchSetting => "this version has no such setting",
        IgnoredReason::ConflictsWithPolicy => "it conflicts with a value the policy fixes",
    }
}

/// `{"settings": {key: value}}`; with `is_effective` also `"sources"`, by
/// key, and `"policy"` when the machine has one.
pub fn show_json(settings: &Settings, is_effective: bool) -> Value {
    let values: serde_json::Map<String, Value> = SETTING_KINDS
        .iter()
        .map(|(key, _)| ((*key).to_owned(), settings.value(key).clone()))
        .collect();
    let mut document = json!({ "settings": values });
    if is_effective {
        document["sources"] = json!(settings.sources());
        if let Some(policy) = &settings.policy {
            document["policy"] = json!(policy);
        }
    }
    document
}

/// `{"key", "value", "source"}`.
pub fn entry_json(settings: &Settings, key: &str) -> Value {
    json!({ "key": key, "value": settings.value(key), "source": settings.source(key) })
}
