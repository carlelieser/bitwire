//! What one job's connections learn about the server's `Content-Digest`
//! (ARCHITECTURE §7.6): which digests are worth checking, and what to do
//! when bytes fail one. A range that fails is fetched again once; failing
//! again with other bytes fails the job, while the same bytes hashing alike
//! twice show the digest itself is wrong, and the job stops checking it.

use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ports::{ContentDigests, JobRecord};

use super::content_check::Mismatch;

/// What a connection does with a response that failed its digest.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Drop its bytes and fetch them again.
    Refetch,
    /// Keep its bytes: the job already ignores the digest.
    Ignore,
    /// The same bytes failed it the same way twice, so the digest looks
    /// wrong; whether the job may ignore it depends on its checksums.
    SameTwice,
    /// Drop its bytes and fail the job.
    Fail,
}

#[derive(Debug)]
pub(crate) struct RangeChecks {
    /// Digests of the whole file. A server that sends one of them as the
    /// `Content-Digest` of part of the file mislabels it.
    whole_file: Vec<(Algorithm, Digest)>,
    size: Option<u64>,
    /// A response gave a content digest worth checking, in this attempt
    /// or, as the job keeps, in an earlier one.
    has_seen_digests: AtomicBool,
    found: Mutex<Found>,
}

#[derive(Debug, Default)]
struct Found {
    is_ignored: bool,
    /// What each range that failed hashed to.
    failed: Vec<(Range<u64>, Algorithm, Digest)>,
    /// Where each request started whose response's digests covered more
    /// than it.
    overreached: Vec<u64>,
    /// The piece checksums to store on the job, once the attempt ends.
    pieces: Vec<Checksum>,
}

/// What the attempt learned, for the job to keep.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Learned {
    pub is_ignored: bool,
    pub has_seen_digests: bool,
    pub pieces: Vec<Checksum>,
}

impl RangeChecks {
    /// The checks for `job`, whose resource holds `size` bytes.
    pub fn new(job: &JobRecord, size: Option<u64>) -> Self {
        let whole_file = job
            .checksums
            .iter()
            .filter(|checksum| checksum.scope == ChecksumScope::WholeFile)
            .map(|checksum| (checksum.algorithm.clone(), checksum.expected.clone()))
            .collect();
        let found = Found {
            is_ignored: job.ignores_content_digest,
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

    /// Whether requests go a piece at a time: the job has seen content
    /// digests and still checks them.
    pub fn is_by_piece(&self) -> bool {
        self.has_seen_digests() && !self.lock().is_ignored
    }

    pub fn saw_digests(&self) {
        self.has_seen_digests.store(true, Ordering::Relaxed);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Found> {
        self.found.lock().expect("range checks lock")
    }

    /// The digests of `digests` worth checking: none once the job ignores
    /// `Content-Digest`, and, on part of the file, none that equals a
    /// whole-file digest.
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

    /// What to do with a response that failed its digest as `mismatch`
    /// says, keeping what the job should store.
    pub fn judge(&self, mismatch: &Mismatch) -> Verdict {
        let mut found = self.lock();
        if found.is_ignored {
            return Verdict::Ignore;
        }
        let earlier = found
            .failed
            .iter()
            .find(|(covers, algorithm, _)| *covers == mismatch.covers && *algorithm == mismatch.algorithm);
        let verdict = match earlier {
            None => Verdict::Refetch,
            Some((_, _, actual)) if *actual == mismatch.actual => Verdict::SameTwice,
            Some(_) => Verdict::Fail,
        };
        match verdict {
            Verdict::Refetch => found.failed.push((
                mismatch.covers.clone(),
                mismatch.algorithm.clone(),
                mismatch.actual.clone(),
            )),
            Verdict::Fail => found.pieces.push(piece(mismatch)),
            Verdict::Ignore | Verdict::SameTwice => {}
        }
        verdict
    }

    /// Records that the job, with what `mismatch` says stored on it,
    /// ignores `Content-Digest` from now on.
    pub fn ignored(&self, mismatch: &Mismatch) {
        let mut found = self.lock();
        found.is_ignored = true;
        found.pieces.push(piece(mismatch));
    }

    /// Records that the digests of the response to a request from `start`
    /// covered more than it; whether one from there did before.
    pub fn overreached(&self, start: u64) -> bool {
        let mut found = self.lock();
        let is_again = found.overreached.contains(&start);
        if !is_again {
            found.overreached.push(start);
        }
        is_again
    }

    /// Records that the job, with why stored on it, ignores
    /// `Content-Digest` from now on.
    pub fn ignore(&self) {
        self.lock().is_ignored = true;
    }

    /// Records that the job fails on `mismatch`.
    pub fn failed(&self, mismatch: &Mismatch) {
        self.lock().pieces.push(piece(mismatch));
    }

    /// What the job should keep; `None` when nothing new was learned.
    pub fn learned(&self, job: &JobRecord) -> Option<Learned> {
        let found = self.lock();
        let has_seen_digests = self.has_seen_digests();
        let is_new = found.is_ignored != job.ignores_content_digest
            || has_seen_digests != job.has_seen_content_digest
            || !found.pieces.is_empty();
        is_new.then(|| Learned {
            is_ignored: found.is_ignored,
            has_seen_digests,
            pieces: found.pieces.clone(),
        })
    }
}

/// Whether `job`, which still checks `Content-Digest`, knows its server
/// sends one: an earlier response gave one worth checking, or it holds a
/// piece checksum. A digest of the whole file says nothing of responses.
fn is_expecting_digests(job: &JobRecord) -> bool {
    let is_piece = |checksum: &Checksum| matches!(checksum.scope, ChecksumScope::Range(_));
    let is_known = job.has_seen_content_digest || job.checksums.iter().any(is_piece);
    !job.ignores_content_digest && is_known
}

/// The checksum of the piece `mismatch` covers, with what its bytes hashed to.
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

/// `checksums` with `pieces`, each replacing one of the same range and
/// algorithm.
pub(crate) fn with_pieces(checksums: &[Checksum], pieces: Vec<Checksum>) -> Vec<Checksum> {
    let is_replaced = |checksum: &Checksum| {
        let is_piece = matches!(checksum.scope, ChecksumScope::Range(_));
        is_piece
            && pieces
                .iter()
                .any(|piece| piece.scope == checksum.scope && piece.algorithm == checksum.algorithm)
    };
    let kept: Vec<Checksum> = checksums
        .iter()
        .filter(|checksum| !is_replaced(checksum))
        .cloned()
        .collect();
    kept.into_iter().chain(pieces).collect()
}
