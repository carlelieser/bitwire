//! A verifier that reports how many bytes it hashed, so a test can tell
//! when hashing happened.

use std::sync::Arc;

use async_trait::async_trait;
use bw_core::checksum::{Algorithm, Digest};
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, Hasher, Retry, SignatureCheck, Signer, VerifyError, VerifyPort};
use bw_testkit::fakes::FnvVerifier;
use bytes::Bytes;
use tokio::sync::watch;

/// FNV-1a, counting the bytes it was given.
#[derive(Default)]
pub struct Counting {
    pub inner: FnvVerifier,
    pub hashed: Arc<watch::Sender<u64>>,
    /// Lists its algorithms but makes no hasher, as a faulty plugin might.
    pub is_faulty: bool,
}

struct CountingHasher {
    inner: Box<dyn Hasher>,
    hashed: Arc<watch::Sender<u64>>,
}

impl Hasher for CountingHasher {
    fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
        self.hashed.send_modify(|hashed| *hashed += data.len() as u64);
    }

    fn finish(self: Box<Self>) -> Digest {
        self.inner.finish()
    }
}

#[async_trait]
impl VerifyPort for Counting {
    fn id(&self) -> AdapterId {
        self.inner.id()
    }

    fn algorithms(&self) -> &[Algorithm] {
        self.inner.algorithms()
    }

    fn signature_schemes(&self) -> &[String] {
        &[]
    }

    async fn hasher(&self, algorithm: &Algorithm) -> Result<Box<dyn Hasher>, VerifyError> {
        if self.is_faulty {
            let failure =
                AdapterFailure::new(JobErrorKind::PluginFault, Retry::Fatal, "the verifier crashed");
            return Err(VerifyError::Failed(failure));
        }
        let inner = self.inner.hasher(algorithm).await?;
        Ok(Box::new(CountingHasher {
            inner,
            hashed: Arc::clone(&self.hashed),
        }))
    }

    async fn hash(&self, hasher: Box<dyn Hasher>, chunks: Vec<Bytes>) -> Box<dyn Hasher> {
        self.inner.hash(hasher, chunks).await
    }

    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError> {
        self.inner.verify_signature(check).await
    }
}
