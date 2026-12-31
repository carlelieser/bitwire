use std::ffi::{OsStr, OsString};
use std::io;

use windows_registry::{CURRENT_USER, HSTRING, Key};
use windows_result::HRESULT;

use super::{NOT_FOUND, RunValues};

// The rule's code, which every system's tests use, is Windows' own.
const _: () = assert!(HRESULT::from_win32(2).0 == NOT_FOUND);

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRunValues;

fn absent_as_none<T>(result: windows_result::Result<T>) -> io::Result<Option<T>> {
    super::absent_as_none(result, |error| error.code().0).map_err(io::Error::from)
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

    fn dword(&self, key: &str, name: &str) -> io::Result<Option<u32>> {
        absent_as_none(CURRENT_USER.open(key).and_then(|key| key.get_u32(name)))
    }

    fn open_for_write(&self, key: &str) -> io::Result<()> {
        writable(key).map(|_| ()).map_err(io::Error::from)
    }
}
