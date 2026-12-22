use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use bytes::Bytes;

use super::AdapterFailure;
use crate::checksum::{Algorithm, Digest};
use crate::ids::AdapterId;

/// Computes checksum algorithms and checks signature schemes
/// (ARCHITECTURE §6.5, §7.6). The built-in `digest` adapter covers MD5,
/// SHA-1, SHA-256, SHA-512, and BLAKE3; plugins add others.
#[async_trait]
pub trait VerifyPort: Send + Sync {
    fn id(&self) -> AdapterId;

    fn algorithms(&self) -> &[Algorithm];

    /// Signature schemes, such as `openpgp`, `minisign`, `sigstore`.
    fn signature_schemes(&self) -> &[String];

    async fn hasher(&self, algorithm: &Algorithm) -> Result<Box<dyn Hasher>, VerifyError>;

    /// Feeds `chunks`, in order, to `hasher`, one of its own, and hands it
    /// back. Hashing is CPU work: the built-in adapter does it on the
    /// blocking pool, so it holds up no async task.
    async fn hash(&self, hasher: Box<dyn Hasher>, chunks: Vec<Bytes>) -> Box<dyn Hasher>;

    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError>;
}

/// An incremental hash over a file's bytes, fed in order.
pub trait Hasher: Send {
    fn update(&mut self, data: &[u8]);

    fn finish(self: Box<Self>) -> Digest;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureCheck {
    pub scheme: String,
    /// The finalized file the signature covers.
    pub file: PathBuf,
    pub signature: Vec<u8>,
}

/// Who signed a verified file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signer {
    pub identity: String,
    pub key_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyError {
    /// No such algorithm here; the checksum is shown as unsupported, not enforced.
    UnsupportedAlgorithm(Algorithm),
    UnsupportedScheme(String),
    /// The signature does not match (`signature_invalid`), or the verifier faulted.
    Failed(AdapterFailure),
}

impl fmt::Display for VerifyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedAlgorithm(algorithm) => write!(formatter, "unsupported algorithm {algorithm}"),
            Self::UnsupportedScheme(scheme) => write!(formatter, "unsupported signature scheme {scheme}"),
            Self::Failed(failure) => write!(formatter, "verification failed: {failure}"),
        }
    }
}

impl std::error::Error for VerifyError {}
