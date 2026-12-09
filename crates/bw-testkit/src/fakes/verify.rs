use std::sync::LazyLock;

use async_trait::async_trait;
use bw_core::checksum::{Algorithm, Digest};
use bw_core::ids::AdapterId;
use bw_core::ports::{Hasher, SignatureCheck, Signer, VerifyError, VerifyPort};

/// The one algorithm [`FnvVerifier`] computes: 64-bit FNV-1a. Not
/// cryptographic; it only exercises the verifier plumbing.
pub static FNV1A_64: LazyLock<Algorithm> = LazyLock::new(|| Algorithm::from_name("fnv1a64"));

const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0100_0000_01b3;

/// Computes FNV-1a and supports no signature scheme.
#[derive(Debug)]
pub struct FnvVerifier {
    algorithms: Vec<Algorithm>,
}

impl Default for FnvVerifier {
    fn default() -> Self {
        Self {
            algorithms: vec![FNV1A_64.clone()],
        }
    }
}

struct Fnv(u64);

impl Hasher for Fnv {
    fn update(&mut self, data: &[u8]) {
        self.0 = data
            .iter()
            .fold(self.0, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(PRIME));
    }

    fn finish(self: Box<Self>) -> Digest {
        Digest::from_bytes(self.0.to_be_bytes().to_vec())
    }
}

#[async_trait]
impl VerifyPort for FnvVerifier {
    fn id(&self) -> AdapterId {
        AdapterId::new("fnv")
    }

    fn algorithms(&self) -> &[Algorithm] {
        &self.algorithms
    }

    fn signature_schemes(&self) -> &[String] {
        &[]
    }

    async fn hasher(&self, algorithm: &Algorithm) -> Result<Box<dyn Hasher>, VerifyError> {
        if self.algorithms.contains(algorithm) {
            return Ok(Box::new(Fnv(OFFSET_BASIS)));
        }
        Err(VerifyError::UnsupportedAlgorithm(algorithm.clone()))
    }

    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError> {
        Err(VerifyError::UnsupportedScheme(check.scheme))
    }
}
