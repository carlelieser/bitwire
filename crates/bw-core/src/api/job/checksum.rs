//! A job's checksums as clients see them (FEATURES §5 "Integrity").

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChecksumView {
    /// Lowercase: `md5`, `sha1`, `sha256`, `sha512`, `blake3`, or a
    /// verifier plugin's name, which keeps its dashes (`xxh-128`).
    pub algorithm: String,
    /// Hexadecimal.
    pub expected: String,
    pub origin: ChecksumOriginView,
    pub status: ChecksumStatus,
    /// Hexadecimal digest the file had when last hashed; set once hashed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    /// Unix seconds the file was found to match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<i64>,
    /// MD5 and SHA-1, which no longer resist deliberate tampering.
    pub is_weak: bool,
    /// `[start, end)` of the bytes a piece checksum covers, such as the
    /// `Content-Digest` of one response; absent for the whole file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[u64; 2]>,
}

/// Where a checksum came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChecksumOriginView {
    /// `job.add` or `job.update`.
    User,
    /// `Repr-Digest` and similar response headers.
    Header,
    Metalink,
    /// A `.sha256` or `SHA256SUMS` file next to the URL.
    Sidecar,
    Plugin,
}

/// What verifying against a checksum found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChecksumStatus {
    /// Not hashed yet; a job that is `verifying` reports its progress in `job.progress`.
    Unverified,
    Verified,
    /// The file's digest differs; `actual` holds it.
    Mismatch,
    /// No verifier computes the algorithm, so the checksum is not enforced.
    Unsupported,
    /// A piece's digest from the server that the bytes failed twice, hashing
    /// the same both times: the digest is wrong, so the job stopped
    /// checking `Content-Digest`; whole-file checksums still apply.
    Ignored,
}

impl From<ChecksumOrigin> for ChecksumOriginView {
    fn from(origin: ChecksumOrigin) -> Self {
        match origin {
            ChecksumOrigin::User => Self::User,
            ChecksumOrigin::Header | ChecksumOrigin::Body => Self::Header,
            ChecksumOrigin::Metalink => Self::Metalink,
            ChecksumOrigin::Sidecar => Self::Sidecar,
            ChecksumOrigin::Plugin => Self::Plugin,
        }
    }
}

impl ChecksumView {
    /// The view of `checksum` on a job that may have stopped checking
    /// `Content-Digest`, so that its piece checksums are not enforced.
    pub fn new(
        checksum: &Checksum,
        is_supported: &impl Fn(&Algorithm) -> bool,
        ignores_content_digest: bool,
    ) -> Self {
        let range = match &checksum.scope {
            ChecksumScope::WholeFile => None,
            ChecksumScope::Range(range) => Some([range.start, range.end]),
        };
        let status = if range.is_some() && ignores_content_digest {
            ChecksumStatus::Ignored
        } else if checksum.is_mismatch() {
            ChecksumStatus::Mismatch
        } else if checksum.is_verified() {
            ChecksumStatus::Verified
        } else if is_supported(&checksum.algorithm) {
            ChecksumStatus::Unverified
        } else {
            ChecksumStatus::Unsupported
        };
        Self {
            algorithm: checksum.algorithm.name().to_owned(),
            expected: checksum.expected.to_hex(),
            origin: checksum.origin.into(),
            status,
            actual: checksum.actual.as_ref().map(crate::checksum::Digest::to_hex),
            verified_at: checksum.verified_at.map(|at| at.0),
            is_weak: checksum.algorithm.is_weak(),
            range,
        }
    }
}
