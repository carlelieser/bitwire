//! Bytes that fail a digest are fetched again once; the same range hashing
//! alike twice shows the digest itself is wrong, so the job stops checking it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ports::{ContentDigests, JobRecord};

use super::content_check::Mismatch;
use super::failed_bytes::FailedBytes;
pub(crate) use super::failed_bytes::Verdict;

#[derive(Debug)]
pub(crate) struct RangeChecks {
    /// Digests of the whole file. A server that sends one of them as the
    /// `Content-Digest` of part of the file mislabels it.
    whole_file: Vec<(Algorithm, Digest)>,
    size: Option<u64>,
    has_seen_digests: AtomicBool,
    found: Mutex<Found>,
}

#[derive(Debug, Default)]
struct Found {
    is_ignored: bool,
    failed: FailedBytes,
    overreached: Vec<u64>,
    pieces: Vec<Checksum>,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Learned {
    pub is_ignored: bool,
    pub has_seen_digests: bool,
    pub pieces: Vec<Checksum>,
}

impl RangeChecks {
    pub fn new(job: &JobRecord, size: Option<u64>) -> Self {
        let whole_file = job
            .content
            .checksums
            .iter()
            .filter(|checksum| checksum.scope == ChecksumScope::WholeFile)
            .map(|checksum| (checksum.algorithm.clone(), checksum.expected.clone()))
            .collect();
        let found = Found {
            is_ignored: job.content.ignores_content_digest,
            ..Found::default()
        };
        Self {
            whole_file,
            size,
            has_seen_digests: AtomicBool::new(is_expecting_digests(job)),
            found: Mutex::new(found),
        }
    }

    pub fn has_seen_digests(&self) -> bool {
        self.has_seen_digests.load(Ordering::Relaxed)
    }

    pub fn is_by_piece(&self) -> bool {
        self.has_seen_digests() && !self.lock().is_ignored
    }

    pub fn saw_digests(&self) {
        self.has_seen_digests.store(true, Ordering::Relaxed);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Found> {
        self.found.lock().expect("range checks lock")
    }

    pub fn usable(&self, digests: &ContentDigests) -> Vec<(Algorithm, Digest)> {
        if self.lock().is_ignored {
            return Vec::new();
        }
        let is_whole_file = self.size == Some(digests.covers.end) && digests.covers.start == 0;
        let is_mislabeled = |digest: &(Algorithm, Digest)| !is_whole_file && self.whole_file.contains(digest);
        digests
            .digests
            .iter()
            .filter(|digest| !is_mislabeled(digest))
            .cloned()
            .collect()
    }

    pub fn judge(&self, mismatch: &Mismatch) -> Verdict {
        let mut found = self.lock();
        if found.is_ignored {
            return Verdict::Ignore;
        }
        let verdict = found.failed.judge(mismatch);
        if verdict == Verdict::Fail {
            found.pieces.push(piece(mismatch));
        }
        verdict
    }

    pub fn ignored(&self, mismatch: &Mismatch) {
        let mut found = self.lock();
        found.is_ignored = true;
        found.pieces.push(piece(mismatch));
    }

    pub fn overreached(&self, start: u64) -> bool {
        let mut found = self.lock();
        let is_again = found.overreached.contains(&start);
        if !is_again {
            found.overreached.push(start);
        }
        is_again
    }

    pub fn ignore(&self) {
        self.lock().is_ignored = true;
    }

    pub fn failed(&self, mismatch: &Mismatch) {
        self.lock().pieces.push(piece(mismatch));
    }

    pub fn learned(&self, job: &JobRecord) -> Option<Learned> {
        let found = self.lock();
        let has_seen_digests = self.has_seen_digests();
        let is_new = found.is_ignored != job.content.ignores_content_digest
            || has_seen_digests != job.content.has_seen_content_digest
            || !found.pieces.is_empty();
        is_new.then(|| Learned {
            is_ignored: found.is_ignored,
            has_seen_digests,
            pieces: found.pieces.clone(),
        })
    }
}

/// A digest of the whole file says nothing of responses.
fn is_expecting_digests(job: &JobRecord) -> bool {
    let is_piece = |checksum: &Checksum| matches!(checksum.scope, ChecksumScope::Range(_));
    let is_known = job.content.has_seen_content_digest || job.content.checksums.iter().any(is_piece);
    !job.content.ignores_content_digest && is_known
}

pub(crate) fn piece(mismatch: &Mismatch) -> Checksum {
    Checksum {
        algorithm: mismatch.algorithm.clone(),
        expected: mismatch.expected.clone(),
        scope: ChecksumScope::Range(mismatch.covers.clone()),
        resource: None,
        origin: ChecksumOrigin::Header,
        actual: Some(mismatch.actual.clone()),
        verified_at: None,
    }
}
