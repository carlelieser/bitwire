use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;
use bytes::Bytes;

use super::AdapterFailure;
use crate::checksum::{Algorithm, Digest};
use crate::ids::AdapterId;

#[async_trait]
pub trait VerifyPort: Send + Sync {
    fn id(&self) -> AdapterId;

    fn algorithms(&self) -> &[Algorithm];

    fn signature_schemes(&self) -> &[String];

    async fn hasher(&self, algorithm: &Algorithm) -> Result<Box<dyn Hasher>, VerifyError>;

    /// Hashing is CPU work, so the built-in adapter runs it on the blocking pool.
    async fn hash(&self, hasher: Box<dyn Hasher>, chunks: Vec<Bytes>) -> Box<dyn Hasher>;

    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError>;
}

pub trait Hasher: Send {
    fn update(&mut self, data: &[u8]);

    fn finish(self: Box<Self>) -> Digest;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureCheck {
    pub scheme: String,
    pub file: PathBuf,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signer {
    pub identity: String,
    pub key_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyError {
    /// Shown as unsupported, not enforced.
    UnsupportedAlgorithm(Algorithm),
    UnsupportedScheme(String),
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
