use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::plugin::{FieldPairs, is_extension_key};
use crate::request::Secret;

pub const MAX_FIELDS: usize = 64;
/// Counted in Unicode scalar values.
pub const MAX_VALUE_CHARS: usize = 4_096;
pub const MAX_ITEMS: usize = 1_000;
pub const MAX_FIELD_ID_BYTES: usize = 1_024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValuesMap {
    Answers,
    StepOptions,
}

impl ValuesMap {
    pub fn max_extensions(self) -> usize {
        match self {
            Self::Answers => 1,
            Self::StepOptions => 16,
        }
    }
}

pub type ExtensionValues = BTreeMap<String, FieldValues>;

pub type FieldValues = BTreeMap<String, FieldValue>;

/// A field's value, as the add dialog sends it: `string`, `text`, `url`,
/// and `select` a string, `number` a number, `bool` a boolean, `list` and
/// `multiselect` a list of strings, `map` an object of strings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum FieldValue {
    Text(String),
    Number(serde_json::Number),
    Bool(bool),
    List(Vec<String>),
    Map(BTreeMap<String, String>),
}

impl FieldValue {
    pub fn wit_text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            other => serde_json::to_string(other).expect("a field value serializes"),
        }
    }

    fn is_within(&self) -> bool {
        let fits = |text: &String| text.chars().count() <= MAX_VALUE_CHARS;
        match self {
            Self::Text(text) => fits(text),
            Self::Number(_) | Self::Bool(_) => true,
            Self::List(items) => items.len() <= MAX_ITEMS && items.iter().all(fits),
            Self::Map(entries) => {
                entries.len() <= MAX_ITEMS && entries.iter().all(|(key, value)| fits(key) && fits(value))
            }
        }
    }
}

/// Sorted, so the first refusal does not depend on the client's map order.
pub fn refused_at(values: &ExtensionValues, map: ValuesMap, at: &str) -> Option<String> {
    let is_map_refused =
        values.len() > map.max_extensions() || !values.keys().all(|key| is_extension_key(key));
    if is_map_refused {
        return Some(at.to_owned());
    }
    values.iter().find_map(|(key, fields)| {
        let set = format!(r#"{at}["{key}"]"#);
        if fields.len() > MAX_FIELDS || !fields.keys().all(|id| is_field_id(id)) {
            return Some(set);
        }
        let (id, _) = fields.iter().find(|(_, value)| !value.is_within())?;
        Some(format!(r#"{set}["{id}"]"#))
    })
}

fn is_field_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_FIELD_ID_BYTES && !id.contains(['"', '[', ']'])
}

pub fn stored(values: &ExtensionValues) -> Vec<(String, FieldPairs)> {
    values
        .iter()
        .map(|(key, fields)| {
            let pairs = fields
                .iter()
                .map(|(id, value)| (id.clone(), Secret::new(value.wit_text())))
                .collect();
            (key.clone(), pairs)
        })
        .collect()
}
