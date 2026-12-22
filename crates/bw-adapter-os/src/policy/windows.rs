use bw_core::ports::{ManagedPolicy, PolicyError, PolicyPort};
use windows_registry::{LOCAL_MACHINE, Type, Value};
use windows_result::HRESULT;

use super::registry::{RegistryContents, RegistryValue, from_registry};

const POLICY_KEY: &str = r"Software\Policies\Bitwire";
/// `ERROR_FILE_NOT_FOUND`: no such key.
const NOT_FOUND: u32 = 2;

/// `HKEY_LOCAL_MACHINE\Software\Policies\Bitwire`: the policy of Windows.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsPolicy;

impl WindowsPolicy {
    pub fn new() -> Self {
        Self
    }
}

impl PolicyPort for WindowsPolicy {
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError> {
        let origin = format!(r"HKEY_LOCAL_MACHINE\{POLICY_KEY}");
        let refused = |reason: String| PolicyError {
            origin: origin.clone(),
            reason,
        };
        let key = match LOCAL_MACHINE.open(POLICY_KEY) {
            Ok(key) => key,
            Err(error) if error.code() == HRESULT::from_win32(NOT_FOUND) => return Ok(None),
            Err(error) => return Err(refused(error.message())),
        };
        let mut contents = RegistryContents::default();
        for (name, value) in key.values().map_err(|error| refused(error.message()))? {
            let converted = registry_value(value).map_err(|reason| refused(format!("{name} {reason}")))?;
            contents.values.push((name, converted));
        }
        contents.subkeys = key.keys().map_err(|error| refused(error.message()))?.collect();
        from_registry(&origin, contents).map(Some)
    }
}

fn registry_value(value: Value) -> Result<RegistryValue, String> {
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
