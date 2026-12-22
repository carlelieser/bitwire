//! The built-in `digest` verifier (ARCHITECTURE §6.5, §7.6): MD5, SHA-1,
//! SHA-256, SHA-512, and BLAKE3. SHA-1 and SHA-2 pick the CPU's hashing
//! instructions at run time; BLAKE3 uses its SIMD code.

// An engine's stderr may be a pipe nobody reads; it says what it must through its warnings.
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

use async_trait::async_trait;
use bw_core::checksum::{Algorithm, Digest};
use bw_core::ids::AdapterId;
use bw_core::ports::{Hasher, SignatureCheck, Signer, VerifyError, VerifyPort};
use bytes::Bytes;
use sha2::digest::Digest as _;

/// Computes the five built-in checksum algorithms; checks no signatures.
#[derive(Debug)]
pub struct DigestVerifier {
    algorithms: Vec<Algorithm>,
}

impl Default for DigestVerifier {
    fn default() -> Self {
        Self {
            algorithms: vec![
                Algorithm::Md5,
                Algorithm::Sha1,
                Algorithm::Sha256,
                Algorithm::Sha512,
                Algorithm::Blake3,
            ],
        }
    }
}

/// A RustCrypto hash.
struct Crypto<D>(D);

impl<D: sha2::digest::Digest + Send> Hasher for Crypto<D> {
    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }

    fn finish(self: Box<Self>) -> Digest {
        Digest::from_bytes(self.0.finalize().to_vec())
    }
}

struct Blake3(blake3::Hasher);

impl Hasher for Blake3 {
    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }

    fn finish(self: Box<Self>) -> Digest {
        Digest::from_bytes(self.0.finalize().as_bytes().to_vec())
    }
}

fn hasher(algorithm: &Algorithm) -> Option<Box<dyn Hasher>> {
    let hasher: Box<dyn Hasher> = match algorithm {
        Algorithm::Md5 => Box::new(Crypto(md5::Md5::new())),
        Algorithm::Sha1 => Box::new(Crypto(sha1::Sha1::new())),
        Algorithm::Sha256 => Box::new(Crypto(sha2::Sha256::new())),
        Algorithm::Sha512 => Box::new(Crypto(sha2::Sha512::new())),
        Algorithm::Blake3 => Box::new(Blake3(blake3::Hasher::new())),
        Algorithm::Other(_) => return None,
    };
    Some(hasher)
}

#[async_trait]
impl VerifyPort for DigestVerifier {
    fn id(&self) -> AdapterId {
        AdapterId::new("digest")
    }

    fn algorithms(&self) -> &[Algorithm] {
        &self.algorithms
    }

    fn signature_schemes(&self) -> &[String] {
        &[]
    }

    async fn hasher(&self, algorithm: &Algorithm) -> Result<Box<dyn Hasher>, VerifyError> {
        hasher(algorithm).ok_or_else(|| VerifyError::UnsupportedAlgorithm(algorithm.clone()))
    }

    async fn hash(&self, mut hasher: Box<dyn Hasher>, chunks: Vec<Bytes>) -> Box<dyn Hasher> {
        let hashing = tokio::task::spawn_blocking(move || {
            for chunk in &chunks {
                hasher.update(chunk);
            }
            hasher
        });
        hashing
            .await
            .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
    }

    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError> {
        Err(VerifyError::UnsupportedScheme(check.scheme))
    }
}
