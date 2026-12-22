use bw_core::ports::{ManagedPolicy, PolicyError};
use serde_json::{Map, Value};

#[cfg(windows)]
use bw_core::ports::PolicyPort;

/// What a value under the policy key holds, by its registry type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryValue {
    /// `REG_DWORD`: a number, or a switch as 0 or 1.
    Number(u32),
    /// `REG_SZ`: text such as `"5MB"`.
    Text(String),
    /// `REG_EXPAND_SZ`: text the system expands variables in when asked to;
    /// the engine does not ask, so it is refused.
    ExpandText(String),
    /// `REG_MULTI_SZ`: a list.
    List(Vec<String>),
    /// Any other type, by its registry name.
    Other(String),
}

/// The values under `origin`, each named by its dotted key, as a policy. A
/// value of a type no setting takes refuses it, naming the value.
pub fn from_registry(
    origin: &str,
    values: Vec<(String, RegistryValue)>,
) -> Result<ManagedPolicy, PolicyError> {
    let mut converted = Map::new();
    for (name, value) in values {
        let json = json(value).map_err(|reason| PolicyError {
            origin: origin.to_owned(),
            reason: format!("{name} {reason}"),
        })?;
        converted.insert(name, json);
    }
    Ok(ManagedPolicy {
        origin: origin.to_owned(),
        values: converted,
    })
}

fn json(value: RegistryValue) -> Result<Value, String> {
    match value {
        RegistryValue::Number(number) => Ok(Value::from(number)),
        RegistryValue::Text(text) => Ok(Value::String(text)),
        RegistryValue::ExpandText(_) => Err("is REG_EXPAND_SZ; REG_SZ is required".to_owned()),
        RegistryValue::List(items) => Ok(without_blanks(items)),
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
            let converted = registry_value(value).map_err(|reason| refused(format!("{name} {reason}")))?;
            values.push((name, converted));
        }
        from_registry(&origin, values).map(Some)
    }
}

#[cfg(windows)]
fn registry_value(value: windows_registry::Value) -> Result<RegistryValue, String> {
    use windows_registry::Type;
    let converted = match value.ty() {
        Type::U32 => u32::try_from(value).map(RegistryValue::Number),
        Type::String => String::try_from(value).map(RegistryValue::Text),
        Type::ExpandString => String::try_from(value).map(RegistryValue::ExpandText),
        Type::MultiString => Vec::<String>::try_from(value).map(RegistryValue::List),
        Type::U64 => return Ok(RegistryValue::Other("REG_QWORD".to_owned())),
        Type::Bytes => return Ok(RegistryValue::Other("REG_BINARY".to_owned())),
        Type::Other(number) => return Ok(RegistryValue::Other(format!("registry type {number}"))),
    };
    converted.map_err(|error| format!("cannot be read: {}", error.message()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ORIGIN: &str = r"HKEY_LOCAL_MACHINE\Software\Policies\Bitwire";

    fn named(name: &str, value: RegistryValue) -> Vec<(String, RegistryValue)> {
        vec![(name.to_owned(), value)]
    }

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
                RegistryValue::List(vec!["iso".to_owned(), String::new(), "zip".to_owned()]),
            ),
        ];

        let policy = from_registry(ORIGIN, values).expect("converted");

        assert_eq!(policy.origin, ORIGIN);
        assert_eq!(
            Value::Object(policy.values),
            json!({
                "connections.per_job": 3,
                "limits.download": "5MB",
                "clipboard.extensions": ["iso", "zip"],
            })
        );
    }

    #[test]
    fn an_expandable_string_is_refused_naming_the_value_and_the_type_required() {
        let values = named(
            "storage.default_dir",
            RegistryValue::ExpandText("%USERPROFILE%".to_owned()),
        );

        let error = from_registry(ORIGIN, values).expect_err("refused");

        assert_eq!(error.origin, ORIGIN);
        assert!(error.reason.contains("storage.default_dir"), "{error}");
        assert!(error.reason.contains("REG_SZ is required"), "{error}");
    }

    #[test]
    fn a_type_no_setting_takes_is_refused_naming_the_value_and_the_type() {
        let values = named(
            "connections.per_job",
            RegistryValue::Other("REG_QWORD".to_owned()),
        );

        let error = from_registry(ORIGIN, values).expect_err("refused");

        assert!(error.reason.contains("connections.per_job"), "{error}");
        assert!(error.reason.contains("REG_QWORD"), "{error}");
    }
}
