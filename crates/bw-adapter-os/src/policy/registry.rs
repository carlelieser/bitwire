use std::collections::BTreeMap;

use bw_core::ports::{ManagedPolicy, PolicyError};
use serde_json::{Map, Value};

/// What a value under the policy key holds, by its registry type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryValue {
    /// `REG_DWORD`: a number, or a switch as 0 or 1.
    Number(u32),
    /// `REG_SZ`: text, such as `"5MB"`, or a number or a list written as
    /// text (`"3"`, `"a, b"`) as a variable writes it.
    Text(String),
    /// `REG_EXPAND_SZ`: text the system expands variables in when asked to;
    /// the engine does not ask, so it is refused.
    ExpandText(String),
    /// `REG_MULTI_SZ`: a list.
    List(Vec<String>),
    /// Any other type, by its registry name.
    Other(String),
}

/// What is under the policy key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegistryContents {
    pub values: Vec<(String, RegistryValue)>,
    /// Names of the keys under it, which the policy has no use for.
    pub subkeys: Vec<String>,
}

enum Converted {
    Typed(Value),
    Text(String),
}

/// The contents of the key `origin` as a policy: each value named by its
/// dotted key, in lowercase since the registry does not tell case apart. A
/// subkey, or a value of a type no setting takes, refuses it naming that.
pub fn from_registry(origin: &str, contents: RegistryContents) -> Result<ManagedPolicy, PolicyError> {
    let refused = |reason: String| PolicyError {
        origin: origin.to_owned(),
        reason,
    };
    if let Some(subkey) = contents.subkeys.first() {
        let reason = format!("{subkey} is a subkey; the policy holds values only, one per setting");
        return Err(refused(reason));
    }
    let mut policy = ManagedPolicy {
        origin: origin.to_owned(),
        values: Map::new(),
        texts: BTreeMap::new(),
    };
    for (name, value) in contents.values {
        let name = name.to_lowercase();
        match convert(value).map_err(|reason| refused(format!("{name} {reason}")))? {
            Converted::Typed(json) => policy.values.insert(name, json),
            Converted::Text(text) => policy.texts.insert(name, text).map(Value::String),
        };
    }
    Ok(policy)
}

fn convert(value: RegistryValue) -> Result<Converted, String> {
    match value {
        RegistryValue::Number(number) => Ok(Converted::Typed(Value::from(number))),
        RegistryValue::Text(text) => Ok(Converted::Text(text)),
        RegistryValue::ExpandText(_) => Err("is REG_EXPAND_SZ; REG_SZ is required".to_owned()),
        RegistryValue::List(items) => Ok(Converted::Typed(without_blanks(items))),
        RegistryValue::Other(name) => Err(format!(
            "is {name}; REG_DWORD, REG_SZ, or REG_MULTI_SZ is required"
        )),
    }
}

/// A list's end marks read as empty items.
fn without_blanks(items: Vec<String>) -> Value {
    items
        .into_iter()
        .filter(|item| !item.is_empty())
        .map(Value::String)
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ORIGIN: &str = r"HKEY_LOCAL_MACHINE\Software\Policies\Bitwire";

    fn values(values: Vec<(&str, RegistryValue)>) -> RegistryContents {
        RegistryContents {
            values: values
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
            subkeys: Vec::new(),
        }
    }

    fn refusal(contents: RegistryContents) -> String {
        from_registry(ORIGIN, contents).expect_err("refused").to_string()
    }

    #[test]
    fn a_number_and_a_list_read_as_typed_json_and_text_stays_text() {
        let contents = values(vec![
            ("connections.per_job", RegistryValue::Number(3)),
            ("limits.download", RegistryValue::Text("5MB".to_owned())),
            (
                "clipboard.extensions",
                RegistryValue::List(vec!["iso".to_owned(), String::new(), "zip".to_owned()]),
            ),
        ]);

        let policy = from_registry(ORIGIN, contents).expect("converted");

        assert_eq!(policy.origin, ORIGIN);
        assert_eq!(
            Value::Object(policy.values),
            json!({ "connections.per_job": 3, "clipboard.extensions": ["iso", "zip"] })
        );
        assert_eq!(
            policy.texts.into_iter().collect::<Vec<_>>(),
            [("limits.download".to_owned(), "5MB".to_owned())]
        );
    }

    #[test]
    fn a_string_for_a_number_or_a_list_is_kept_as_text_for_the_key_to_read() {
        let contents = values(vec![
            ("connections.per_job", RegistryValue::Text("3".to_owned())),
            ("clipboard.extensions", RegistryValue::Text("iso, zip".to_owned())),
        ]);

        let policy = from_registry(ORIGIN, contents).expect("converted");

        assert!(policy.values.is_empty());
        assert_eq!(policy.texts["connections.per_job"], "3");
        assert_eq!(policy.texts["clipboard.extensions"], "iso, zip");
    }

    #[test]
    fn names_are_matched_without_regard_to_case() {
        let contents = values(vec![
            ("Connections.Per_Job", RegistryValue::Number(3)),
            ("LIMITS.DOWNLOAD", RegistryValue::Text("5MB".to_owned())),
        ]);

        let policy = from_registry(ORIGIN, contents).expect("converted");

        assert_eq!(policy.values["connections.per_job"], json!(3));
        assert_eq!(policy.texts["limits.download"], "5MB");
    }

    #[test]
    fn an_expandable_string_is_refused_naming_the_value_and_the_type_required() {
        let contents = values(vec![(
            "storage.default_dir",
            RegistryValue::ExpandText("%USERPROFILE%".to_owned()),
        )]);

        let reason = refusal(contents);

        assert!(reason.contains(ORIGIN), "{reason}");
        assert!(reason.contains("storage.default_dir"), "{reason}");
        assert!(reason.contains("REG_SZ is required"), "{reason}");
    }

    #[test]
    fn a_type_no_setting_takes_is_refused_naming_the_value_and_the_type() {
        let contents = values(vec![(
            "connections.per_job",
            RegistryValue::Other("REG_QWORD".to_owned()),
        )]);

        let reason = refusal(contents);

        assert!(reason.contains("connections.per_job"), "{reason}");
        assert!(reason.contains("REG_QWORD"), "{reason}");
    }

    #[test]
    fn a_subkey_is_refused_naming_it() {
        let contents = RegistryContents {
            subkeys: vec!["Connections".to_owned()],
            ..values(vec![("update.check", RegistryValue::Number(0))])
        };

        let reason = refusal(contents);

        assert!(reason.contains(ORIGIN), "{reason}");
        assert!(reason.contains("Connections is a subkey"), "{reason}");
    }
}
