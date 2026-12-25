//! The settings that differ from their defaults, as `engine.diagnostics`
//! shows them: each by how its key is diagnosed, never by its text unless
//! the key holds only a number, a switch, or a choice (FEATURES F-7.3).

use bw_core::api::diagnostics::{ChangedSetting, ShownValue};
use bw_core::api::settings::{Diagnosed, SettingSources, SettingsView, diagnosed};
use serde_json::{Map, Value};

use super::LiveSettings;
use super::keys::KEYS;
use super::view::view;

impl LiveSettings {
    /// Every setting whose value in effect is not its default, in the
    /// table's order.
    pub fn changed(&self) -> Vec<ChangedSetting> {
        let now = by_key(&view(&self.get(), SettingSources::new()));
        let defaults = by_key(&view(self.layers.defaults(), SettingSources::new()));
        let changes = KEYS
            .iter()
            .filter(|key| now.get(key.name) != defaults.get(key.name));
        changes
            .filter_map(|key| shown(diagnosed(key.name), key.name, now.get(key.name)))
            .collect()
    }
}

fn by_key(view: &SettingsView) -> Map<String, Value> {
    match serde_json::to_value(view).expect("settings serialize") {
        Value::Object(map) => map,
        _ => unreachable!("settings serialize to an object"),
    }
}

/// `name`, diagnosed as `class`, as a report shows it with `value` in
/// effect; a value of another shape than its class's is shown only as
/// changed.
fn shown(class: Diagnosed, name: &str, value: Option<&Value>) -> Option<ChangedSetting> {
    let key = name.to_owned();
    let changed = ChangedSetting::Changed { key: key.clone() };
    let setting = match class {
        Diagnosed::Never => return None,
        Diagnosed::ChangedOnly => changed,
        Diagnosed::Count => match value.and_then(Value::as_array) {
            Some(entries) => ChangedSetting::Count {
                key,
                count: u64::try_from(entries.len()).unwrap_or(u64::MAX),
            },
            None => changed,
        },
        Diagnosed::Value => match value.and_then(scalar) {
            Some(value) => ChangedSetting::Value { key, value },
            None => changed,
        },
    };
    Some(setting)
}

fn scalar(value: &Value) -> Option<ShownValue> {
    match value {
        Value::Bool(switch) => Some(ShownValue::Switch(*switch)),
        Value::Number(number) => number.as_u64().map(ShownValue::Number),
        Value::String(text) => Some(ShownValue::Text(text.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn changed(key: &str) -> Option<ChangedSetting> {
        Some(ChangedSetting::Changed { key: key.to_owned() })
    }

    #[test]
    fn a_secret_is_left_out_and_text_is_shown_only_as_changed() {
        let text = json!("s3cr3t");

        assert_eq!(shown(Diagnosed::Never, "proxy.password", Some(&text)), None);
        assert_eq!(
            shown(Diagnosed::ChangedOnly, "a.path", Some(&text)),
            changed("a.path")
        );
    }

    #[test]
    fn a_value_of_another_shape_than_its_class_is_shown_only_as_changed() {
        let listed = json!(["a"]);
        let text = json!("a");

        assert_eq!(
            shown(Diagnosed::Value, "a.value", Some(&listed)),
            changed("a.value")
        );
        assert_eq!(shown(Diagnosed::Count, "a.list", Some(&text)), changed("a.list"));
        assert_eq!(shown(Diagnosed::Value, "a.value", None), changed("a.value"));
    }
}
