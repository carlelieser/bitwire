//! Checking one response against the digests it gives of its content
//! (`Content-Digest`, ARCHITECTURE §7.6). Every byte read is hashed,
//! claimed or not, and the verdict comes when the last byte the digests
//! cover is read. Until then none of the response's bytes count as on disk.

use std::ops::Range;

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ContentDigests, Retry};
use bw_core::request::RangeRequest;
use bytes::Bytes;

use super::Fetch;
use crate::actor::Halt;
use crate::verify::{HasherFailure, Hashers};

/// Bytes gathered before they are hashed on the blocking pool.
const BATCH: usize = 1024 * 1024;

pub(super) struct ContentCheck {
    covers: Range<u64>,
    expected: Vec<(Algorithm, Digest)>,
    hashers: Hashers,
    batch: Vec<Bytes>,
    batched: usize,
}

/// The digest a response's bytes failed, and what they hashed to.
#[derive(Debug)]
pub(crate) struct Mismatch {
    pub covers: Range<u64>,
    pub algorithm: Algorithm,
    pub expected: Digest,
    pub actual: Digest,
}

impl ContentCheck {
    /// A check of the response to a request for `requested`; `None` when it
    /// gives no digest worth checking that a verifier computes. Digests of
    /// bytes the request does not read whole cannot be checked, so the
    /// response is refused.
    pub async fn start(
        fetch: &Fetch,
        digests: Option<&ContentDigests>,
        requested: &Range<u64>,
    ) -> Result<Option<Self>, Halt> {
        let Some(digests) = digests else {
            return Ok(None);
        };
        let expected = fetch.range_checks.usable(digests);
        if expected.is_empty() {
            return Ok(None);
        }
        uncheckable(&digests.covers, requested).map_or(Ok(()), Err)?;
        let mut algorithms: Vec<Algorithm> = Vec::new();
        for (algorithm, _) in &expected {
            if !algorithms.contains(algorithm) {
                algorithms.push(algorithm.clone());
            }
        }
        let hashers = Hashers::new(&fetch.verifiers, algorithms)
            .await
            .map_err(HasherFailure::halt)?;
        let check = Self {
            covers: digests.covers.clone(),
            expected,
            hashers,
            batch: Vec::new(),
            batched: 0,
        };
        Ok((!check.hashers.is_empty()).then_some(check))
    }

    /// Hashes `bytes`, the next the response holds.
    pub async fn read(&mut self, bytes: Bytes) {
        self.batched += bytes.len();
        self.batch.push(bytes);
        if self.batched >= BATCH {
            self.batched = 0;
            self.hashers.update(std::mem::take(&mut self.batch)).await;
        }
    }

    /// The digests as checksums of the whole file, as a body that cannot
    /// be asked for in pieces gives them.
    pub fn as_whole_file(&self) -> Vec<Checksum> {
        let checksum = |(algorithm, expected): &(Algorithm, Digest)| Checksum {
            algorithm: algorithm.clone(),
            expected: expected.clone(),
            scope: ChecksumScope::WholeFile,
            resource: None,
            origin: ChecksumOrigin::Header,
            actual: None,
            verified_at: None,
        };
        self.expected.iter().map(checksum).collect()
    }

    /// Whether the digests cover a body to its end, whatever its length.
    pub fn is_open_ended(&self) -> bool {
        self.covers.end == RangeRequest::OPEN_END
    }

    /// How many bytes the digests cover.
    pub fn covered(&self) -> u64 {
        self.covers.end - self.covers.start
    }

    /// Whether every byte the digests cover was read by `position`. Digests
    /// of a body of unknown length cover it up to the end of the stream.
    pub fn is_complete(&self, position: u64) -> bool {
        position >= self.covers.end
    }

    /// The first digest the bytes read fail; each algorithm must match
    /// every digest the response gives in it.
    pub async fn finish(mut self) -> Result<(), Mismatch> {
        self.hashers.update(std::mem::take(&mut self.batch)).await;
        let found = self.hashers.finish();
        let failed = found.into_iter().find_map(|(algorithm, actual)| {
            let expected = self
                .expected
                .iter()
                .find(|(expected, digest)| *expected == algorithm && *digest != actual)?;
            Some((algorithm, expected.1.clone(), actual))
        });
        match failed {
            Some((algorithm, expected, actual)) => Err(Mismatch {
                covers: self.covers,
                algorithm,
                expected,
                actual,
            }),
            None => Ok(()),
        }
    }
}

/// Why digests that cover `covers` cannot be checked on a response to a
/// request for `requested`, if they cannot: they cover bytes before it, or
/// past its end, such as a `200` to a closed range or a larger `206`.
fn uncheckable(covers: &Range<u64>, requested: &Range<u64>) -> Option<Halt> {
    let is_within = covers.start == requested.start && covers.end <= requested.end;
    if is_within {
        return None;
    }
    let end = |end: u64| match end {
        RangeRequest::OPEN_END => "the end".to_owned(),
        end => format!("byte {end}"),
    };
    let message = format!(
        "the server's Content-Digest covers bytes {} to {}, not the {} to {} asked for",
        covers.start,
        end(covers.end),
        requested.start,
        end(requested.end),
    );
    Some(Halt::from(AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        message,
    )))
}
