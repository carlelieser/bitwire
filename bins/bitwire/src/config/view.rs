//! `settings.get`'s answer, by key.

use bw_core::api::settings::{
    ABSENT_WHEN_UNLIMITED, PolicyView, SETTING_KINDS, SettingLayer, SettingSource, SettingSources,
    SettingsView,
};
use serde_json::{Map, Value};

use crate::exit;
use crate::failure::Failure;

pub struct Settings {
    values: Map<String, Value>,
    sources: SettingSources,
    pub policy: Option<PolicyView>,
}

impl Settings {
    /// Every setting has a value: the download limit the engine leaves out
    /// is none; any other key it leaves out is a failure, never `unlimited`.
    pub fn new(view: SettingsView) -> Result<Self, Failure> {
        let Value::Object(mut values) = serde_json::to_value(&view).expect("settings are plain JSON") else {
            unreachable!("settings are an object");
        };
        values.remove("sources");
        values.remove("policy");
        for (key, _) in SETTING_KINDS {
            if values.contains_key(*key) {
                continue;
            }
            if *key != ABSENT_WHEN_UNLIMITED {
                let message = format!("the engine's settings have no {key}");
                return Err(Failure::new(exit::FAILURE, message));
            }
            values.insert((*key).to_owned(), Value::Null);
        }
        Ok(Self {
            values,
            sources: view.sources,
            policy: view.policy,
        })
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
