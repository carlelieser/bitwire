//! `settings.get`'s answer, by key.

use bw_core::api::settings::{
    PolicyView, SETTING_KINDS, SettingLayer, SettingSource, SettingSources, SettingsView,
};
use serde_json::{Map, Value};

pub struct Settings {
    values: Map<String, Value>,
    sources: SettingSources,
    pub policy: Option<PolicyView>,
}

impl Settings {
    /// Every setting has a value: one the engine leaves out is unlimited.
    pub fn new(view: SettingsView) -> Self {
        let Value::Object(mut values) = serde_json::to_value(&view).expect("settings are plain JSON") else {
            unreachable!("settings are an object");
        };
        values.remove("sources");
        values.remove("policy");
        for (key, _) in SETTING_KINDS {
            values.entry(*key).or_insert(Value::Null);
        }
        Self {
            values,
            sources: view.sources,
            policy: view.policy,
        }
    }

    pub fn value(&self, key: &str) -> &Value {
        self.values.get(key).unwrap_or(&Value::Null)
    }

    pub fn source(&self, key: &str) -> SettingSource {
        self.sources.get(key).cloned().unwrap_or(SettingSource {
            layer: SettingLayer::Default,
            origin: None,
        })
    }

    pub fn sources(&self) -> &SettingSources {
        &self.sources
    }
}
