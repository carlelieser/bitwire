use std::ffi::{OsStr, OsString};
use std::io;

use windows_registry::{CURRENT_USER, HSTRING};

use super::HostRegistry;
use crate::login_item::absent_as_none;

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemHostRegistry;

impl HostRegistry for SystemHostRegistry {
    fn text(&self, key: &str, name: &str) -> io::Result<Option<OsString>> {
        let value = absent_as_none(
            CURRENT_USER.open(key).and_then(|key| key.get_hstring(name)),
            |error| error.code().0,
        )
        .map_err(io::Error::from)?;
        Ok(value.map(|value| value.to_os_string()))
    }

    fn set_text(&self, key: &str, name: &str, data: &OsStr) -> io::Result<()> {
        CURRENT_USER
            .create(key)
            .and_then(|key| key.set_hstring(name, &HSTRING::from(data)))
            .map_err(io::Error::from)
    }
}
