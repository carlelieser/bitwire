//! Lets a row sent again after a lost reply be answered with the job it made.

use std::fmt;
use std::path::Path;

use sha2::{Digest as _, Sha256};

use crate::ids::JobId;

const KEY_DIGITS: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AddKey(String);

impl AddKey {
    pub fn parse(text: &str) -> Option<Self> {
        let is_hex = text.bytes().all(|byte| byte.is_ascii_hexdigit());
        (text.len() == KEY_DIGITS && is_hex).then(|| Self(text.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AddKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fingerprint(pub [u8; 32]);

impl Fingerprint {
    pub fn of(form: &[u8]) -> Self {
        Self(Sha256::digest(form).into())
    }

    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }
}

/// Tagged by encoding, so two folders the system tells apart never share a form.
pub fn folder_form(folder: &Path) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        format!("u:{}", hex(folder.as_os_str().as_bytes()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        wide_form(folder.as_os_str().encode_wide())
    }
}

pub fn wide_form(units: impl IntoIterator<Item = u16>) -> String {
    let bytes: Vec<u8> = units.into_iter().flat_map(u16::to_le_bytes).collect();
    format!("w:{}", hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldKey {
    pub key: AddKey,
    pub job: JobId,
    pub fingerprint: Fingerprint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRefusal {
    Repeated,
    Reused,
}

impl fmt::Display for KeyRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Repeated => "an earlier row of the add has the same key",
            Self::Reused => "a job holds the key for another row",
        })
    }
}
