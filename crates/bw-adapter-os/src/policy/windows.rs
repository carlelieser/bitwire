mod enumerate;

use std::string::FromUtf16Error;

use bw_core::ports::{ManagedPolicy, PolicyError, PolicyPort};
use windows_registry::{Key, LOCAL_MACHINE, Type, Value};
use windows_result::{Error, HRESULT};

use super::registry::{RegistryContents, RegistryValue, from_registry};
use super::wide;
use enumerate::RawValue;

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
        read_key(LOCAL_MACHINE, POLICY_KEY, &origin)
    }
}

/// The policy under `path` in `root`, refused naming `origin`.
fn read_key(root: &Key, path: &str, origin: &str) -> Result<Option<ManagedPolicy>, PolicyError> {
    let refused = |reason: String| PolicyError {
        origin: origin.to_owned(),
        reason,
    };
    let key = match root.open(path) {
        Ok(key) => key,
        Err(error) if error.code() == HRESULT::from_win32(NOT_FOUND) => return Ok(None),
        Err(error) => return Err(refused(error.message())),
    };
    let contents = contents(&key).map_err(refused)?;
    from_registry(origin, contents).map(Some)
}

fn contents(key: &Key) -> Result<RegistryContents, String> {
    let mut contents = RegistryContents::default();
    for raw in enumerate::values(key).map_err(|error| error.message())? {
        let name = decoded_name("value", &raw.name)?;
        let converted = registry_value(as_value(&raw)).map_err(|reason| format!("{name} {reason}"))?;
        contents.values.push((name, converted));
    }
    for raw in enumerate::subkeys(key).map_err(|error| error.message())? {
        contents.subkeys.push(decoded_name("subkey", &raw)?);
    }
    Ok(contents)
}

/// A name that is not Unicode is refused: a lossy copy would name a
/// setting the administrator did not write.
fn decoded_name(kind: &str, raw: &[u16]) -> Result<String, String> {
    wide::name(raw).map_err(|error| {
        let shown = String::from_utf16_lossy(raw);
        format!("the {kind} name {shown} cannot be read: {}", unreadable(error))
    })
}

fn unreadable(error: FromUtf16Error) -> String {
    Error::from(error).message()
}

fn as_value(raw: &RawValue) -> Value {
    let mut value = Value::from(raw.data.as_slice());
    value.set_ty(Type::from(raw.kind));
    value
}

fn registry_value(value: Value) -> Result<RegistryValue, String> {
    let converted = match value.ty() {
        Type::U32 => u32::try_from(value).map(RegistryValue::Number),
        Type::String => String::try_from(value).map(RegistryValue::Text),
        Type::ExpandString => String::try_from(value).map(RegistryValue::ExpandText),
        Type::MultiString => wide::multi_string(value.as_wide())
            .map(RegistryValue::List)
            .map_err(Error::from),
        Type::U64 => return Ok(RegistryValue::Other("REG_QWORD".to_owned())),
        Type::Bytes => return Ok(RegistryValue::Other("REG_BINARY".to_owned())),
        Type::Other(number) => return Ok(RegistryValue::Other(format!("registry type {number}"))),
    };
    converted.map_err(|error| format!("cannot be read: {}", error.message()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use windows_registry::CURRENT_USER;

    use super::*;

    const ORIGIN: &str = r"HKEY_CURRENT_USER\test policy";

    /// A key of this test process's own under the current user, removed as
    /// the test ends.
    struct TestKey {
        path: String,
        key: Key,
    }

    impl TestKey {
        fn new(test: &str) -> Self {
            let path = format!(r"Software\BitwireTests\{test}-{}", std::process::id());
            let key = CURRENT_USER.create(&path).expect("test key created");
            Self { path, key }
        }

        fn set_list(&self, name: &str, wide: &[u16]) {
            let bytes: Vec<u8> = wide.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            self.key
                .set_bytes(name, Type::MultiString, &bytes)
                .expect("list written");
        }

        fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError> {
            read_key(CURRENT_USER, &self.path, ORIGIN)
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            CURRENT_USER.remove_tree(&self.path).expect("test key removed");
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn a_list_item_with_a_lone_surrogate_refuses_the_policy_naming_the_value() {
        let test_key = TestKey::new("lone-surrogate-list");
        let mut data = wide("iso");
        data.extend([0, 0xD800, 0, 0]);
        test_key.set_list("clipboard.extensions", &data);

        let refusal = test_key.read().expect_err("refused").to_string();

        assert!(refusal.contains(ORIGIN), "{refusal}");
        assert!(
            refusal.contains("clipboard.extensions cannot be read"),
            "{refusal}"
        );
        assert!(!refusal.contains('\u{FFFD}'), "{refusal}");
    }

    #[test]
    fn a_list_and_an_empty_list_read_back_exactly() {
        let test_key = TestKey::new("lists");
        let mut data = wide("iso");
        data.push(0);
        data.extend(wide("zip"));
        data.extend([0, 0]);
        test_key.set_list("clipboard.extensions", &data);
        test_key.set_list("clipboard.hosts", &[0]);

        let policy = test_key.read().expect("read").expect("a policy");

        assert_eq!(policy.values["clipboard.extensions"], json!(["iso", "zip"]));
        assert_eq!(policy.values["clipboard.hosts"], json!([]));
    }
}
