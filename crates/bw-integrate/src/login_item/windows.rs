//! The current user's registry values, through `windows-registry`.

use std::ffi::{OsStr, OsString};
use std::io;

use windows_registry::{CURRENT_USER, HSTRING, Key};
use windows_result::HRESULT;

use super::RunValues;

/// The real registry.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRunValues;

/// `ERROR_FILE_NOT_FOUND`: no such key or value.
const NOT_FOUND: HRESULT = HRESULT::from_win32(2);

fn absent_as_none<T>(result: windows_result::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.code() == NOT_FOUND => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn writable(key: &str) -> windows_result::Result<Key> {
    CURRENT_USER.options().read().write().open(key)
}

impl RunValues for SystemRunValues {
    fn text(&self, key: &str, name: &str) -> io::Result<Option<OsString>> {
        let value = absent_as_none(CURRENT_USER.open(key).and_then(|key| key.get_hstring(name)))?;
        Ok(value.map(|value| value.to_os_string()))
    }

    fn bytes(&self, key: &str, name: &str) -> io::Result<Option<Vec<u8>>> {
        let value = absent_as_none(CURRENT_USER.open(key).and_then(|key| key.get_value(name)))?;
        Ok(value.map(|value| value.to_vec()))
    }

    fn set_text(&self, key: &str, name: &str, data: &OsStr) -> io::Result<()> {
        CURRENT_USER
            .create(key)
            .and_then(|key| key.set_hstring(name, &HSTRING::from(data)))
            .map_err(io::Error::from)
    }

    fn remove(&self, key: &str, name: &str) -> io::Result<()> {
        absent_as_none(writable(key).and_then(|key| key.remove_value(name))).map(drop)
    }
}
