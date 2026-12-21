//! Each response that gives a digest of its content is checked when it
//! ends (ARCHITECTURE §7.6): a range that fails is fetched again alone,
//! through the retry policy, and its blocks show as failed until it is
//! written again. A range that keeps failing fails the job with
//! `checksum_mismatch`, and no file takes the final name.

mod support;

use std::sync::Arc;

use async_trait::async_trait;
use bw_core::checksum::{Algorithm, Digest};
use bw_core::ids::{AdapterId, JobId};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::ports::{Hasher, SignatureCheck, Signer, VerifyError, VerifyPort};
use bw_testkit::fakes::{FNV1A_32, FNV1A_64, FnvVerifier};
use support::served::{Fixture, Served, Setup, UNIT, body, checksum, fnv, storage};
use support::within;
use tokio::sync::watch;

fn mismatch() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    })
}

/// Serves `len` bytes whose streams give an FNV-1a 32 content digest, and
/// whose probe gives the FNV-1a 64 digest of the whole body.
async fn digested(len: u64) -> Served {
    let whole = fnv(&body(len)).await;
    Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(len), vec![checksum(FNV1A_64.clone(), whole)])
    }
}

async fn failed_blocks(fixture: &Fixture, id: JobId) -> Vec<std::ops::Range<u64>> {
    fixture.engine.segments(id).await.expect("segments").failed
}

#[tokio::test(start_paused = true)]
async fn a_range_failing_its_content_digest_is_fetched_again_alone() {
    let protocol = Arc::new(digested(4 * UNIT).await);
    protocol.wrong_content_at.lock().expect("wrong").push(2 * UNIT);
    let setup = Setup {
        connections: 4,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;

    let id = fixture.add().await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(
        opens,
        [0, UNIT, 2 * UNIT, 2 * UNIT, 3 * UNIT],
        "only the bad range again"
    );
    assert!(done.checksums[0].is_verified(), "the whole file still verified");
    assert!(failed_blocks(&fixture, id).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_range_that_keeps_failing_fails_the_job_and_shows_its_blocks() {
    let protocol = Arc::new(digested(2 * UNIT).await);
    protocol
        .wrong_content_at
        .lock()
        .expect("wrong")
        .extend([UNIT; 64]);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;

    let id = fixture.add().await;
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch());
    assert_eq!(failed_blocks(&fixture, id).await, vec![(UNIT..2 * UNIT)]);
    assert_eq!(
        fixture.storage.file(&fixture.target()),
        None,
        "the file was placed"
    );
    let tries = protocol.opens().iter().filter(|at| **at == UNIT).count();
    assert_eq!(tries, 11, "the first try and retry.max_attempts more");
}

#[tokio::test(start_paused = true)]
async fn failed_blocks_outlast_a_restart_and_a_retry_fetches_only_them() {
    let protocol = Arc::new(digested(2 * UNIT).await);
    protocol
        .wrong_content_at
        .lock()
        .expect("wrong")
        .extend([UNIT; 11]);
    let (state, storage) = (Arc::default(), storage());
    let setup = |protocol: &Arc<Served>| Setup {
        state: Arc::clone(&state),
        storage: Arc::clone(&storage),
        connections: 2,
        ..Setup::new(Arc::clone(protocol))
    };
    let first = Fixture::start(setup(&protocol)).await;
    let id = first.add().await;
    assert_eq!(first.settled(id).await.state, mismatch());
    first.engine.stop().await;
    let again = Fixture::start(setup(&protocol)).await;
    assert_eq!(
        failed_blocks(&again, id).await,
        vec![(UNIT..2 * UNIT)],
        "kept across the restart"
    );
    let opened_before = protocol.opens().len();

    again.engine.retry(id, false).await.expect("retry");
    let done = again.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(
        protocol.opens()[opened_before..],
        [UNIT],
        "the failed range alone"
    );
    let placed = again.storage.file(&again.target());
    assert_eq!(placed.as_deref(), Some(&body(2 * UNIT)[..]));
}

#[tokio::test(start_paused = true)]
async fn a_redownload_forgets_the_failed_blocks() {
    let protocol = Arc::new(digested(2 * UNIT).await);
    protocol
        .wrong_content_at
        .lock()
        .expect("wrong")
        .extend([UNIT; 11]);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    assert_eq!(fixture.settled(id).await.state, mismatch());

    fixture.engine.retry(id, true).await.expect("re-download");

    assert!(failed_blocks(&fixture, id).await.is_empty());
    assert_eq!(fixture.settled(id).await.state, State::Complete);
}

#[tokio::test(start_paused = true)]
async fn a_job_paused_while_a_failed_range_waits_resumes_to_a_verified_file() {
    let protocol = Arc::new(Served {
        gate_at: UNIT + UNIT / 2,
        ..digested(2 * UNIT).await
    });
    protocol.wrong_content_at.lock().expect("wrong").push(0);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    assert!(within(reached.wait_for(|is_held| *is_held)).await.is_some());
    let mut count = fixture.events.count.subscribe();
    let rejected = within(async {
        while failed_blocks(&fixture, id).await.is_empty() {
            count.changed().await.expect("the engine publishes");
        }
    });
    assert!(rejected.await.is_some(), "the first range was never rejected");

    fixture.engine.pause(id).await.expect("pause");
    protocol.gate.send_replace(true);
    fixture.engine.resume(id).await.expect("resume");
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert!(done.checksums[0].is_verified());
    assert_eq!(done.mismatch_restarts, 0);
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

    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError> {
        self.inner.verify_signature(check).await
    }
}

/// The first range arrives with a flipped byte, which hashing during the
/// transfer reads, a chunk at a time, before the range's last byte and its
/// content digest arrive. The whole file must then be hashed again from its start, not
/// judged on the dropped bytes.
#[tokio::test(start_paused = true)]
async fn hashing_that_read_a_rejected_range_starts_over() {
    let protocol = Arc::new(Served {
        corrupt_downloads: 1,
        gate_at: 8 * UNIT - 1,
        ..digested(16 * UNIT).await
    });
    let verifier = Arc::new(Reporting::default());
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start_verifying(setup, verifier.clone()).await;
    let id = fixture.add().await;
    let mut whole_file = verifier.whole_file.subscribe();
    let has_read = within(whole_file.wait_for(|hashed| *hashed >= 4 * UNIT))
        .await
        .is_some();
    assert!(has_read, "hashing never read the first range");

    protocol.gate.send_replace(true);
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete);
    assert_eq!(done.mismatch_restarts, 0, "judged on dropped bytes");
    let placed = fixture.storage.file(&fixture.target());
    assert_eq!(placed.as_deref(), Some(&body(16 * UNIT)[..]));
}
