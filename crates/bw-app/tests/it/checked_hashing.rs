//! Hashing during the transfer reads only bytes that count as on disk, so
//! a response under a content check is not hashed before it passes
//! (ARCHITECTURE §7.6).

use std::sync::Arc;

use crate::support::served::{Fixture, Served, Setup, UNIT, body, checksum, fnv};
use crate::support::{idle, within};
use async_trait::async_trait;
use bw_core::checksum::{Algorithm, Digest};
use bw_core::ids::AdapterId;
use bw_core::job::State;
use bw_core::ports::{Hasher, SignatureCheck, Signer, VerifyError, VerifyPort};
use bw_testkit::fakes::{FNV1A_32, FNV1A_64, FnvVerifier};
use bytes::Bytes;
use tokio::sync::watch;

/// Serves `len` bytes whose streams give an FNV-1a 32 content digest, and
/// whose probe gives the FNV-1a 64 digest of the whole body.
async fn digested(len: u64) -> Served {
    let whole = fnv(&body(len)).await;
    Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(len), vec![checksum(FNV1A_64.clone(), whole)])
    }
}

/// FNV-1a that reports how many bytes its 64-bit hashers, which hash the
/// whole file, were given; the 32-bit ones check content digests.
#[derive(Default)]
struct Reporting {
    inner: FnvVerifier,
    whole_file: Arc<watch::Sender<u64>>,
}

struct ReportingHasher {
    inner: Box<dyn Hasher>,
    reported: Option<Arc<watch::Sender<u64>>>,
}

impl Hasher for ReportingHasher {
    fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
        if let Some(reported) = &self.reported {
            reported.send_modify(|hashed| *hashed += data.len() as u64);
        }
    }

    fn finish(self: Box<Self>) -> Digest {
        self.inner.finish()
    }
}

#[async_trait]
impl VerifyPort for Reporting {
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
        let is_whole_file = *algorithm == *FNV1A_64;
        Ok(Box::new(ReportingHasher {
            inner: self.inner.hasher(algorithm).await?,
            reported: is_whole_file.then(|| Arc::clone(&self.whole_file)),
        }))
    }

    async fn hash(&self, hasher: Box<dyn Hasher>, chunks: Vec<Bytes>) -> Box<dyn Hasher> {
        self.inner.hash(hasher, chunks).await
    }

    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError> {
        self.inner.verify_signature(check).await
    }
}

/// The first range arrives with a flipped byte and is held just before its
/// end. Hashing during the transfer reads only bytes that count as on disk,
/// so it reads none of the range before its content digest is checked,
/// and the whole file is judged on the bytes fetched again.
#[tokio::test(start_paused = true)]
async fn hashing_during_the_transfer_waits_for_a_response_to_pass_its_check() {
    let protocol = Arc::new(Served {
        corrupt_downloads: 1,
        gate_at: 8 * UNIT - 1,
        ..digested(8 * UNIT).await
    });
    let verifier = Arc::new(Reporting::default());
    let fixture = Fixture::start_verifying(Setup::new(protocol.clone()), verifier.clone()).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());
    idle().await;
    assert_eq!(*verifier.whole_file.borrow(), 0, "hashed unchecked bytes");

    protocol.gate.send_replace(true);
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(done.mismatch_restarts, 0, "judged on dropped bytes");
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(8 * UNIT)[..]));
}
