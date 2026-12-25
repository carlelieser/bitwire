//! What `bitwire config` prints. A list is comma-separated, a table list
//! is JSON, no limit reads `unlimited`, and another unset value is empty;
//! the `get` and `set` `--json` document keeps the engine's types, with
//! `null` for no value.

use bw_core::api::settings::{
    ABSENT_WHEN_UNLIMITED, IgnoredReason, SETTING_KINDS, SettingKind, SettingLayer, SettingSource, kind_of,
};
use serde_json::{Value, json};

use super::view::Settings;

pub fn text_of(key: &str, value: &Value) -> String {
    match value {
        Value::Array(_) if kind_of(key) == Some(SettingKind::Json) => value.to_string(),
        Value::Null if key == ABSENT_WHEN_UNLIMITED => "unlimited".to_owned(),
        Value::Null => String::new(),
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

/// What a reset of every setting did, and the keys it could not reset
/// because a variable, a flag, or the managed policy fixes them.
pub fn reset_all_text(settings: &Settings) -> String {
    let done = "Reset every setting except the category lists";
    let fixed: Vec<String> = SETTING_KINDS
        .iter()
        .map(|(key, _)| (*key).to_owned())
        .filter(|key| is_fixed(settings.source(key).layer))
        .collect();
    if fixed.is_empty() {
        return format!("{done}.");
    }
    format!(
        "{done} and these, which another layer fixes:\n{}",
        lines(settings, &fixed, true)
    )
}

fn is_fixed(layer: SettingLayer) -> bool {
    matches!(
        layer,
        SettingLayer::Environment | SettingLayer::Flag | SettingLayer::Policy
    )
}

fn ignored_reason(reason: IgnoredReason) -> &'static str {
    match reason {
        IgnoredReason::NoSuchSetting => "this version has no such setting",
        IgnoredReason::ConflictsWithPolicy => "it conflicts with a value the policy fixes",
    }
}

/// `{"key", "value", "source"}`, the CLI's own document: no RPC result
/// holds one setting.
pub fn entry_json(settings: &Settings, key: &str) -> Value {
    json!({ "key": key, "value": settings.value(key), "source": settings.source(key) })
}
