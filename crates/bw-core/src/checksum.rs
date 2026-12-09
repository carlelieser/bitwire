//! Expected digests and where they came from (ARCHITECTURE §5, §7.6).

use std::fmt;
use std::ops::Range;

use crate::time::Timestamp;

/// A checksum algorithm. Algorithms outside the built-in set are carried by
/// name for verifier plugins.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Algorithm {
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Blake3,
    Other(String),
}

/// Built-in algorithms: name and digest length in bytes.
const BUILT_IN: [(Algorithm, &str, usize); 5] = [
    (Algorithm::Md5, "md5", 16),
    (Algorithm::Sha1, "sha1", 20),
    (Algorithm::Sha256, "sha256", 32),
    (Algorithm::Sha512, "sha512", 64),
    (Algorithm::Blake3, "blake3", 32),
];

impl Algorithm {
    /// Parses a name case-insensitively, ignoring dashes, so `SHA-256` is `sha256`.
    pub fn from_name(name: &str) -> Self {
        let normalized: String = name.chars().filter(|&character| character != '-').collect();
        let normalized = normalized.to_ascii_lowercase();
        BUILT_IN
            .iter()
            .find(|(_, known, _)| *known == normalized)
            .map_or(Self::Other(normalized), |(algorithm, _, _)| algorithm.clone())
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Other(name) => name,
            known => built_in(known).map_or("", |(_, name, _)| name),
        }
    }

    /// Digest length in bytes, when the algorithm is built in.
    pub fn digest_len(&self) -> Option<usize> {
        built_in(self).map(|(_, _, length)| *length)
    }

    /// MD5 and SHA-1 are flagged as weak in the UI.
    pub fn is_weak(&self) -> bool {
        matches!(self, Self::Md5 | Self::Sha1)
    }
}

fn built_in(algorithm: &Algorithm) -> Option<&'static (Algorithm, &'static str, usize)> {
    BUILT_IN.iter().find(|(known, _, _)| known == algorithm)
}

impl fmt::Display for Algorithm {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Raw digest bytes.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Digest(Vec<u8>);

impl Digest {
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Parses hexadecimal, case-insensitively.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let is_even = hex.len().is_multiple_of(2);
        let is_hex = hex.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !(is_even && is_hex) {
            return None;
        }
        let bytes = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| (hex_value(pair[0]) << 4) | hex_value(pair[1]));
        Some(Self(bytes.collect()))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

/// Value of an ASCII hex digit; callers check `is_ascii_hexdigit` first.
fn hex_value(digit: u8) -> u8 {
    match digit {
        b'0'..=b'9' => digit - b'0',
        b'a'..=b'f' => digit - b'a' + 10,
        _ => digit - b'A' + 10,
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Digest({})", self.to_hex())
    }
}

/// What part of the file a checksum covers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ChecksumScope {
    WholeFile,
    /// A piece: a Metalink or torrent piece, or one `Content-Digest` response.
    Range(Range<u64>),
}

/// Where an expected checksum came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChecksumOrigin {
    User,
    Header,
    Metalink,
    Sidecar,
    Plugin,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Checksum {
    pub algorithm: Algorithm,
    pub expected: Digest,
    pub scope: ChecksumScope,
    pub origin: ChecksumOrigin,
    pub verified_at: Option<Timestamp>,
}

/// An expected digest that cannot be right for its algorithm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChecksumError {
    pub algorithm: Algorithm,
    pub input: String,
}

impl fmt::Display for ChecksumError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid {} digest {:?}", self.algorithm, self.input)
    }
}

impl std::error::Error for ChecksumError {}

impl Checksum {
    /// A whole-file checksum from a hex digest, checked against the
    /// algorithm's digest length when it is built in.
    pub fn whole_file(
        algorithm: Algorithm,
        hex: &str,
        origin: ChecksumOrigin,
    ) -> Result<Self, ChecksumError> {
        let digest = Digest::from_hex(hex.trim());
        let expected_len = algorithm.digest_len();
        let is_valid = |digest: &Digest| expected_len.is_none_or(|len| digest.as_bytes().len() == len);
        let expected = digest.filter(is_valid).ok_or_else(|| ChecksumError {
            algorithm: algorithm.clone(),
            input: hex.to_owned(),
        })?;
        Ok(Self {
            algorithm,
            expected,
            scope: ChecksumScope::WholeFile,
            origin,
            verified_at: None,
        })
    }
}
