//! Expected digests and where they came from (ARCHITECTURE §5, §7.6).

use std::fmt;
use std::ops::Range;

use crate::ids::ResourceId;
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
    /// Parses a name case-insensitively. Dashes are ignored in telling a
    /// built-in algorithm, so `SHA-256` is `sha256`; a verifier plugin's
    /// name keeps them, so `XXH-128` is `xxh-128` wherever it is shown.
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
    /// A probe's header, such as `Repr-Digest`.
    Header,
    /// The `Content-Digest` of a body from byte 0 that covers the whole
    /// file; later probes do not replace it.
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

/// An expected digest, and what the last verification computed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Checksum {
    pub algorithm: Algorithm,
    pub expected: Digest,
    pub scope: ChecksumScope,
    /// The resource whose bytes it covers; `None` for the job's only one.
    /// Jobs with several resources (torrents, v0.3) name it.
    pub resource: Option<ResourceId>,
    pub origin: ChecksumOrigin,
    /// The digest the file had when last hashed; differs from `expected`
    /// after a mismatch.
    pub actual: Option<Digest>,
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
    /// algorithm's digest length when it is built in. An empty digest or
    /// algorithm name is refused.
    pub fn whole_file(
        algorithm: Algorithm,
        hex: &str,
        origin: ChecksumOrigin,
    ) -> Result<Self, ChecksumError> {
        let digest = Digest::from_hex(hex.trim()).filter(|digest| !digest.as_bytes().is_empty());
        let expected_len = algorithm.digest_len();
        let is_named = !algorithm.name().is_empty();
        let is_valid = |digest: &Digest| expected_len.is_none_or(|len| digest.as_bytes().len() == len);
        let expected = digest
            .filter(|digest| is_named && is_valid(digest))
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

    /// A whole-file checksum as people write one: `algorithm:hex`, or bare
    /// hex whose length names the algorithm (32 digits MD5, 40 SHA-1, 64
    /// SHA-256, 128 SHA-512). BLAKE3 needs its prefix, as its digests are
    /// as long as SHA-256's.
    pub fn from_text(text: &str, origin: ChecksumOrigin) -> Result<Self, ChecksumError> {
        let text = text.trim();
        let (algorithm, hex) = match text.split_once(':') {
            Some((name, hex)) if is_algorithm_name(name) => (Algorithm::from_name(name), hex),
            Some(_) => (Algorithm::Other(String::new()), text),
            None => (algorithm_of_length(text.len()), text),
        };
        Self::whole_file(algorithm, hex, origin)
    }

    /// Whether the last verification found the file matches.
    pub fn is_verified(&self) -> bool {
        self.verified_at.is_some()
    }

    /// Whether the last verification found a different digest.
    pub fn is_mismatch(&self) -> bool {
        self.actual
            .as_ref()
            .is_some_and(|actual| *actual != self.expected)
    }
}

/// Letters, digits, and dashes, as in `sha-256` or `xxh3`.
fn is_algorithm_name(name: &str) -> bool {
    let is_named = name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    is_named && name.bytes().any(|byte| byte.is_ascii_alphabetic())
}

/// The built-in algorithm a bare hex digest of `length` digits is taken for.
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

/// Whether two checksums expect the same digest of the same bytes.
fn is_same(old: &Checksum, new: &Checksum) -> bool {
    let covered = |checksum: &Checksum| (checksum.scope.clone(), checksum.resource);
    (&old.algorithm, &old.expected) == (&new.algorithm, &new.expected) && covered(old) == covered(new)
}

/// `existing` with the whole-file checksums of `origin` replaced by those
/// just `found` there. One found again unchanged keeps what verifying it
/// found; piece checksums, which no probe finds, stay.
pub fn with_found(existing: &[Checksum], found: &[Checksum], origin: ChecksumOrigin) -> Vec<Checksum> {
    let kept = existing
        .iter()
        .filter(|checksum| checksum.origin != origin || checksum.scope != ChecksumScope::WholeFile)
        .cloned();
    let fresh = found.iter().map(|new| {
        let earlier = existing
            .iter()
            .find(|old| old.origin == origin && is_same(old, new));
        earlier.unwrap_or(new).clone()
    });
    kept.chain(fresh).collect()
}

/// `existing` with those `found` that it lacks added: after a mismatch the
/// checksums the file failed stay, whatever the source says next.
pub fn with_added(existing: &[Checksum], found: &[Checksum]) -> Vec<Checksum> {
    let fresh = found
        .iter()
        .filter(|new| !existing.iter().any(|old| is_same(old, new)));
    existing.iter().chain(fresh).cloned().collect()
}
