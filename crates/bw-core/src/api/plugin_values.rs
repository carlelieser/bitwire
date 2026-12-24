//! The plugin values `job.add` takes (PLUGINS §7.5 "The add dialog", A-97):
//! an entry's `answers` for its resolver and `stepOptions` for its steps,
//! and the call's `options.stepOptions` for its `batch` steps, each a map
//! from `plugin:<id>/<name>` to the extension's field values.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::plugin::{FieldPairs, is_extension_key};
use crate::request::Secret;

/// The most extensions one map names.
pub const MAX_EXTENSIONS: usize = 64;
/// The most fields one extension's values hold.
pub const MAX_FIELDS: usize = 64;
/// The most bytes a string holds: a value, a list item, a map's key or
/// value, or a field id.
pub const MAX_STRING_BYTES: usize = 1_024;
/// The most items a list holds, and entries a map value holds.
pub const MAX_LIST_ITEMS: usize = 64;
/// The most bytes of keys and values one map holds, so a call's values,
/// which every job of the call keeps, stay small.
pub const MAX_VALUES_BYTES: usize = 32 * 1024;

/// Values by extension, `plugin:<id>/<name>`, sorted by code point.
pub type ExtensionValues = BTreeMap<String, FieldValues>;

/// One extension's values, by field id.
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
    /// The value as the WIT's string pairs carry it: a string itself,
    /// anything else its JSON text.
    pub fn wit_text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            other => serde_json::to_string(other).expect("a field value serializes"),
        }
    }

    fn is_within(&self) -> bool {
        let fits = |text: &String| text.len() <= MAX_STRING_BYTES;
        match self {
            Self::Text(text) => fits(text),
            Self::Number(_) | Self::Bool(_) => true,
            Self::List(items) => items.len() <= MAX_LIST_ITEMS && items.iter().all(fits),
            Self::Map(entries) => {
                entries.len() <= MAX_LIST_ITEMS && entries.iter().all(|(key, value)| fits(key) && fits(value))
            }
        }
    }
}

/// Where `values`, given at `at` (such as `inputs[0].answers`), break the
/// grammar or a bound: at the map for its keys, its count, or its bytes;
/// at an extension's values for their count or a field id; at a field for
/// its value. Taken in sorted order, so the first refusal is the same
/// however the client ordered the map.
pub fn refused_at(values: &ExtensionValues, at: &str) -> Option<String> {
    let is_map_refused = values.len() > MAX_EXTENSIONS
        || !values.keys().all(|key| is_extension_key(key))
        || byte_len(values) > MAX_VALUES_BYTES;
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

/// A field id a path can name: within the bound, with no quote or bracket.
fn is_field_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_STRING_BYTES && !id.contains(['"', '[', ']'])
}

fn byte_len(values: &ExtensionValues) -> usize {
    values
        .iter()
        .map(|(key, fields)| {
            let field_bytes: usize = fields
                .iter()
                .map(|(id, value)| id.len() + value.wit_text().len())
                .sum();
            key.len() + field_bytes
        })
        .sum()
}

/// The values as they are stored: by extension, each a field's WIT text,
/// held as a secret.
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
