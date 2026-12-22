//! What a setting allows, sent with a refused value (`data.allowed`) so
//! each client words the refusal itself.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The values a setting takes: its choices, or its kind with its range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", rename_all = "camelCase")]
pub enum AllowedValues {
    /// One of `values`.
    OneOf { values: Vec<String> },
    /// A whole number from `min` to `max`.
    WholeNumber { min: u64, max: u64 },
    /// A size from `min` to `max` bytes, written such as `"1MiB"`.
    Size { min: u64, max: u64 },
    /// A duration from `min` to `max` milliseconds, written such as `"5m"`.
    Duration { min: u64, max: u64 },
}

/// A refused value of the setting `key`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingRefusal {
    pub key: String,
    pub allowed: AllowedValues,
}

/// The names an enum of plain variants is written as, in its order.
pub fn choices<T: JsonSchema>() -> Vec<String> {
    let schema = schemars::schema_for!(T).to_value();
    if let Some(Value::Array(names)) = schema.get("enum") {
        return names
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
    }
    let variants = schema
        .get("oneOf")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    variants
        .filter_map(|variant| variant.get("const").or_else(|| variant.pointer("/enum/0")))
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::settings::{RemoteChange, UpdateChannel};
    use crate::ports::Preallocate;

    #[test]
    fn the_choices_are_the_names_each_variant_is_written_as() {
        assert_eq!(choices::<RemoteChange>(), ["restart", "fail", "trust"]);
        assert_eq!(choices::<UpdateChannel>(), ["stable", "beta"]);
        for name in choices::<Preallocate>() {
            let read: Preallocate = serde_json::from_value(Value::from(name.clone())).expect("a choice");
            assert_eq!(serde_json::to_value(read).expect("written"), Value::from(name));
        }
    }
}
