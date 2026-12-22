use bw_core::ports::ManagedPolicy;
use serde_json::{Map, Value};

#[cfg(windows)]
use bw_core::ports::{PolicyError, PolicyPort};

/// What a value under the policy key holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryValue {
    /// `REG_DWORD`: a number, or a switch as 0 or 1.
    Number(u32),
    /// `REG_SZ`: text such as `"5MB"`.
    Text(String),
    /// `REG_MULTI_SZ`: a list.
    List(Vec<String>),
}

/// The values under `key`, each named by its dotted key, as a policy.
pub fn from_registry(key: &str, values: Vec<(String, RegistryValue)>) -> ManagedPolicy {
    let values = values
        .into_iter()
        .map(|(name, value)| (name, json(value)))
        .collect::<Map<String, Value>>();
    ManagedPolicy {
        origin: key.to_owned(),
        values,
    }
}

fn json(value: RegistryValue) -> Value {
    match value {
        RegistryValue::Number(number) => Value::from(number),
        RegistryValue::Text(text) => Value::String(text),
        RegistryValue::List(items) => items.into_iter().map(Value::String).collect(),
    }
}

#[cfg(windows)]
const POLICY_KEY: &str = r"Software\Policies\Bitwire";

/// `HKEY_LOCAL_MACHINE\Software\Policies\Bitwire`: the policy of Windows.
#[cfg(windows)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsPolicy;

#[cfg(windows)]
impl WindowsPolicy {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl PolicyPort for WindowsPolicy {
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError> {
        let origin = format!(r"HKEY_LOCAL_MACHINE\{POLICY_KEY}");
        let refused = |reason: String| PolicyError {
            origin: origin.clone(),
            reason,
        };
        let key = match windows_registry::LOCAL_MACHINE.open(POLICY_KEY) {
            Ok(key) => key,
            Err(error) if error.code() == windows_result::HRESULT::from_win32(2) => return Ok(None),
            Err(error) => return Err(refused(error.message())),
        };
        let mut values = Vec::new();
        for (name, value) in key.values().map_err(|error| refused(error.message()))? {
            let converted = registry_value(value)
                .ok_or_else(|| refused(format!("{name} holds a value no setting takes")))?;
            values.push((name, converted));
        }
        Ok(Some(from_registry(&origin, values)))
    }
}

#[cfg(windows)]
fn registry_value(value: windows_registry::Value) -> Option<RegistryValue> {
    use windows_registry::Type;
    match value.ty() {
        Type::U32 => u32::try_from(value).ok().map(RegistryValue::Number),
        Type::String | Type::ExpandString => String::try_from(value).ok().map(RegistryValue::Text),
        Type::MultiString => Vec::<String>::try_from(value).ok().map(without_blanks),
        _ => None,
    }
}

/// A list's end marks read as empty items.
#[cfg(windows)]
fn without_blanks(items: Vec<String>) -> RegistryValue {
    RegistryValue::List(items.into_iter().filter(|item| !item.is_empty()).collect())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_value_type_reads_as_the_json_a_setting_takes() {
        let values = vec![
            ("connections.per_job".to_owned(), RegistryValue::Number(3)),
            (
                "limits.download".to_owned(),
                RegistryValue::Text("5MB".to_owned()),
            ),
            (
                "clipboard.extensions".to_owned(),
                RegistryValue::List(vec!["iso".to_owned(), "zip".to_owned()]),
            ),
        ];

        let policy = from_registry(r"HKEY_LOCAL_MACHINE\Software\Policies\Bitwire", values);

        assert_eq!(policy.origin, r"HKEY_LOCAL_MACHINE\Software\Policies\Bitwire");
        assert_eq!(
            Value::Object(policy.values),
            json!({
                "connections.per_job": 3,
                "limits.download": "5MB",
                "clipboard.extensions": ["iso", "zip"],
            })
        );
    }
}
