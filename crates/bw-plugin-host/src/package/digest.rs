use std::fmt;

use sha2::{Digest as _, Sha256};

use super::archive::Entry;

/// The package digest (PLUGINS §3): the SHA-256 of the lines
/// `<sha256-hex>  <path>\n` for every file but the signature, sorted by
/// path. A Sigstore bundle signs this value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PackageDigest([u8; 32]);

impl PackageDigest {
    pub(crate) fn of(entries: &[Entry]) -> Self {
        let mut signed: Vec<&Entry> = entries
            .iter()
            .filter(|entry| entry.path != super::SIGNATURE)
            .collect();
        signed.sort_by(|left, right| left.path.cmp(&right.path));
        let mut lines = String::new();
        for entry in signed {
            let line = format!("{}  {}\n", hex(&Sha256::digest(&entry.bytes)), entry.path);
            lines.push_str(&line);
        }
        Self(Sha256::digest(lines.as_bytes()).into())
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }
}

impl fmt::Display for PackageDigest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
