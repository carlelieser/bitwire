//! `settings.get`'s answer, by key. It is read as the object of dotted
//! keys the engine sends, not as this build's `SettingsView`, so an engine
//! of an earlier build, which lacks the settings added since, still reads
//! (ARCHITECTURE §15, Updates: clients of a different version keep
//! working).

use bw_core::api::settings::{
    KEYS_WITHOUT_DEFAULT, PolicyView, SETTING_KINDS, SettingLayer, SettingSource, SettingSources,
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
    /// A key the engine leaves out while unset is none; any other key it
    /// leaves out is one its build does not have, never `unlimited`.
    pub fn new(view: Value) -> Result<Self, Failure> {
        let Value::Object(mut values) = view else {
            return Err(bad_reply("the settings are not an object"));
        };
        let sources = match values.remove("sources") {
            Some(sources) => {
                serde_json::from_value(sources).map_err(|error| bad_reply(&error.to_string()))?
            }
            None => SettingSources::new(),
        };
        let policy = match values.remove("policy") {
            Some(policy) => {
                Some(serde_json::from_value(policy).map_err(|error| bad_reply(&error.to_string()))?)
            }
            None => None,
        };
        for key in KEYS_WITHOUT_DEFAULT {
            values.entry(key).or_insert(Value::Null);
        }
        Ok(Self {
            values,
            sources,
            policy,
        })
    }

    /// The keys of this build that the engine has, in the order of the
    /// kinds table.
    pub fn keys(&self) -> Vec<String> {
        SETTING_KINDS
            .iter()
            .map(|(key, _)| (*key).to_owned())
            .filter(|key| self.values.contains_key(key))
            .collect()
    }

    /// `key`'s value; a key the engine's build lacks is a failure.
    pub fn held(&self, key: &str) -> Result<&Value, Failure> {
        self.values
            .get(key)
            .ok_or_else(|| Failure::new(exit::FAILURE, format!("the engine's settings have no {key}")))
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
}

fn bad_reply(reason: &str) -> Failure {
    Failure::new(exit::FAILURE, format!("bad reply from engine: {reason}"))
}
