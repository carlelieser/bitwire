use std::fmt;
use std::ops::Range;

use crate::ids::ResourceId;
use crate::time::Timestamp;

mod bounds;

pub use bounds::{
    MAX_ALGORITHM_NAME_BYTES, MAX_CHECKSUM_TEXT_BYTES, MAX_CHECKSUMS, MAX_DIGEST_BYTES, fits, with_added,
    with_found, with_pieces,
};

/// Algorithms outside the built-in set are carried by name for verifier
/// plugins.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Algorithm {
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Blake3,
    Other(String),
}

const BUILT_IN: [(Algorithm, &str, usize); 5] = [
    (Algorithm::Md5, "md5", 16),
    (Algorithm::Sha1, "sha1", 20),
    (Algorithm::Sha256, "sha256", 32),
    (Algorithm::Sha512, "sha512", 64),
    (Algorithm::Blake3, "blake3", 32),
];

impl Algorithm {
    /// Dashes are ignored only for built-in algorithms; a plugin's name is shown as given.
    pub fn from_name(name: &str) -> Self {
        let lowercase = name.to_ascii_lowercase();
        let undashed: String = lowercase.chars().filter(|&character| character != '-').collect();
        BUILT_IN
            .iter()
            .find(|(_, known, _)| *known == undashed)
            .map_or(Self::Other(lowercase), |(algorithm, _, _)| algorithm.clone())
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Other(name) => name,
            known => built_in(known).map_or("", |(_, name, _)| name),
        }
    }

    pub fn digest_len(&self) -> Option<usize> {
        built_in(self).map(|(_, _, length)| *length)
    }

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

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Digest(Vec<u8>);

impl Digest {
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ChecksumScope {
    WholeFile,
    Range(Range<u64>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChecksumOrigin {
    User,
    Header,
    Body,
    Metalink,
    Sidecar,
    Plugin,
}

impl ChecksumOrigin {
    pub const ALL: [Self; 6] = [
        Self::User,
        Self::Header,
        Self::Body,
        Self::Metalink,
        Self::Sidecar,
        Self::Plugin,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Header => "header",
            Self::Body => "body",
            Self::Metalink => "metalink",
            Self::Sidecar => "sidecar",
            Self::Plugin => "plugin",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|origin| origin.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Checksum {
    pub algorithm: Algorithm,
    pub expected: Digest,
    pub scope: ChecksumScope,
    /// `None` for the job's only resource; jobs with several, such as torrents,
    /// name it.
    pub resource: Option<ResourceId>,
    pub origin: ChecksumOrigin,
    pub actual: Option<Digest>,
    pub verified_at: Option<Timestamp>,
}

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
    pub fn whole_file(
        algorithm: Algorithm,
        hex: &str,
        origin: ChecksumOrigin,
    ) -> Result<Self, ChecksumError> {
        let expected = Digest::from_hex(hex.trim())
            .filter(|digest| fits(&algorithm, digest.as_bytes().len()))
            .ok_or_else(|| ChecksumError {
                algorithm: algorithm.clone(),
                input: hex.to_owned(),
            })?;
        Ok(Self {
            algorithm,
            expected,
            scope: ChecksumScope::WholeFile,
            resource: None,
            origin,
            actual: None,
            verified_at: None,
        })
    }

    /// BLAKE3 needs its prefix, as its digests are as long as SHA-256's.
    pub fn from_text(text: &str, origin: ChecksumOrigin) -> Result<Self, ChecksumError> {
        let text = text.trim();
        let (algorithm, hex) = match text.split_once(':') {
            Some((name, hex)) if is_algorithm_name(name) => (Algorithm::from_name(name), hex),
            Some(_) => (Algorithm::Other(String::new()), text),
            None => (algorithm_of_length(text.len()), text),
        };
        Self::whole_file(algorithm, hex, origin)
    }

    pub fn is_verified(&self) -> bool {
        self.verified_at.is_some()
    }

    pub fn is_mismatch(&self) -> bool {
        self.actual
            .as_ref()
            .is_some_and(|actual| *actual != self.expected)
    }
}

fn is_algorithm_name(name: &str) -> bool {
    let is_named = name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    is_named && name.bytes().any(|byte| byte.is_ascii_alphabetic())
}

fn algorithm_of_length(length: usize) -> Algorithm {
    let guessed = [
        Algorithm::Md5,
        Algorithm::Sha1,
        Algorithm::Sha256,
        Algorithm::Sha512,
    ]
    .into_iter()
    .find(|algorithm| algorithm.digest_len().is_some_and(|bytes| bytes * 2 == length));
    guessed.unwrap_or_else(|| Algorithm::Other(String::new()))
}
