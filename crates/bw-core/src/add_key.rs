//! A `job.add` row's add key (ARCHITECTURE §9.2): 128 random bits from the
//! client, stored with the job it added beside a fingerprint of the row, so
//! a row sent again after a lost reply is answered with that job.

use std::fmt;

use sha2::{Digest as _, Sha256};

use crate::ids::JobId;

/// The digits of a key: 128 bits, in hex.
const KEY_DIGITS: usize = 32;

/// A row's add key, 32 hex digits, held in lowercase.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AddKey(String);

impl AddKey {
    /// The key `text` writes, in either case; `None` for anything but 32
    /// hex digits.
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

/// The SHA-256 of a row's canonical form, which tells a row sent again
/// from another sent with the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fingerprint(pub [u8; 32]);

impl Fingerprint {
    /// The fingerprint of `form`, a row's canonical form.
    pub fn of(form: &[u8]) -> Self {
        Self(Sha256::digest(form).into())
    }

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

/// A key a job holds, with the fingerprint of the row that added it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldKey {
    pub key: AddKey,
    pub job: JobId,
    pub fingerprint: Fingerprint,
}

/// Why a row's key was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRefusal {
    /// An earlier row of the same add gave it.
    Repeated,
    /// A job holds it for another row.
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
