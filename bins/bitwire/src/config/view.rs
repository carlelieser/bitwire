//! `settings.get`'s answer, by key. It is read as the object of dotted
//! keys the engine sends, not as this build's `SettingsView`, so an engine
//! of an earlier build, which lacks the settings added since, still reads
//! (ARCHITECTURE §15, Updates: clients of a different version keep
//! working). A key the answer holds must be of its kind, and its sources
//! an object; else the answer is a bad reply.

use bw_core::api::settings::{
    KEYS_WITHOUT_DEFAULT, PolicyView, SETTING_KINDS, SettingKind, SettingLayer, SettingSource, SettingSources,
};
use bw_rpc_client::ClientError;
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
            return Err(bad_reply("the settings are not an object".to_owned()));
        };
        let sources = sources_of(values.remove("sources"))?;
        let policy = match values.remove("policy") {
            Some(policy) => {
                Some(serde_json::from_value(policy).map_err(|error| bad_reply(error.to_string()))?)
            }
            None => None,
        };
        each_of_its_kind(&values)?;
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
            .filter(|key| self.has(key))
            .collect()
    }

    pub fn has(&self, key: &str) -> bool {
        self.values.contains_key(key)
    }

    /// `key`'s value; a key the engine's build lacks is a failure.
    pub fn held(&self, key: &str) -> Result<&Value, Failure> {
        self.values.get(key).ok_or_else(|| missing(key))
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

/// A setting of this build that the running engine's build lacks.
pub fn missing(key: &str) -> Failure {
    Failure::new(exit::FAILURE, format!("the running engine has no setting {key}")).hint(
        "the engine is from an earlier build than this bitwire; restart Bitwire so both are the same version.",
    )
}

fn sources_of(sources: Option<Value>) -> Result<SettingSources, Failure> {
    match sources {
        Some(sources @ Value::Object(_)) => {
            serde_json::from_value(sources).map_err(|error| bad_reply(error.to_string()))
        }
        Some(_) => Err(bad_reply("the settings' sources are not an object".to_owned())),
        None => Err(bad_reply("the settings have no sources".to_owned())),
    }
}

fn each_of_its_kind(values: &Map<String, Value>) -> Result<(), Failure> {
    for (key, kind) in SETTING_KINDS {
        let Some(value) = values.get(*key) else {
            continue;
        };
        if !is_of_kind(*kind, value) {
            return Err(bad_reply(format!("{key} is not {}", kind_name(*kind))));
        }
    }
    Ok(())
}

/// The JSON a key of `kind` holds in `SettingsView`.
fn is_of_kind(kind: SettingKind, value: &Value) -> bool {
    match kind {
        SettingKind::Number => value.is_u64(),
        SettingKind::Switch => value.is_boolean(),
        SettingKind::Text => value.is_string(),
        SettingKind::List => value
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string)),
        SettingKind::Json => value.is_array(),
    }
}

fn kind_name(kind: SettingKind) -> &'static str {
    match kind {
        SettingKind::Number => "a whole number",
        SettingKind::Switch => "true or false",
        SettingKind::Text => "text",
        SettingKind::List => "a list of text",
        SettingKind::Json => "a list",
    }
}

fn bad_reply(reason: String) -> Failure {
    Failure::from(ClientError::Protocol(reason))
}
