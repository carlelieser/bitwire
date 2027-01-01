//! Every byte read is hashed, claimed or not. Until the last byte the
//! digests cover is read, none of the response's bytes count as on disk.

use std::ops::Range;

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest, with_pieces};
use bw_core::ports::{ContentDigests, JobRecord};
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

#[derive(Debug)]
pub(crate) struct Mismatch {
    pub covers: Range<u64>,
    pub algorithm: Algorithm,
    pub expected: Digest,
    pub actual: Digest,
}

pub(super) enum Opened {
    Read(Option<ContentCheck>),
    AskAgain,
}

impl ContentCheck {
    /// Digests of bytes the request does not read whole cannot be checked:
    /// see [`overreached`].
    pub async fn start(
        fetch: &Fetch,
        digests: Option<&ContentDigests>,
        requested: &Range<u64>,
    ) -> Result<Opened, Halt> {
        let Some(digests) = digests else {
            return Ok(Opened::Read(None));
        };
        let expected = fetch.range_checks.usable(digests);
        if expected.is_empty() {
            return Ok(Opened::Read(None));
        }
        let is_within = digests.covers.start == requested.start && digests.covers.end <= requested.end;
        if !is_within {
            return overreached(fetch, requested, digests).await;
        }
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
        Ok(Opened::Read((!check.hashers.is_empty()).then_some(check)))
    }

    pub async fn read(&mut self, bytes: Bytes) {
        self.batched += bytes.len();
        self.batch.push(bytes);
        if self.batched >= BATCH {
            self.batched = 0;
            self.hashers.update(std::mem::take(&mut self.batch)).await;
        }
    }

    pub fn as_whole_file(&self) -> Vec<Checksum> {
        let checksum = |(algorithm, expected): &(Algorithm, Digest)| Checksum {
            algorithm: algorithm.clone(),
            expected: expected.clone(),
            scope: ChecksumScope::WholeFile,
            resource: None,
            origin: ChecksumOrigin::Body,
            actual: None,
            verified_at: None,
        };
        self.expected.iter().map(checksum).collect()
    }

    pub fn is_open_ended(&self) -> bool {
        self.covers.end == RangeRequest::OPEN_END
    }

    pub fn covered(&self) -> u64 {
        self.covers.end - self.covers.start
    }

    /// Digests of a body of unknown length cover it up to the end of the
    /// stream.
    pub fn is_complete(&self, position: u64) -> bool {
        position >= self.covers.end
    }

    /// Each algorithm must match every digest the response gives in it.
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

/// Digests that cover bytes outside the request cannot be checked from what
/// it reads, so the response is asked for again. A second such reply from
/// the same byte shows the server answers so, and the job stops checking
/// its content digests.
async fn overreached(
    fetch: &Fetch,
    requested: &Range<u64>,
    digests: &ContentDigests,
) -> Result<Opened, Halt> {
    if !fetch.range_checks.overreached(requested.start) {
        return Ok(Opened::AskAgain);
    }
    let covers = &digests.covers;
    let end = fetch.size.map_or(covers.end, |size| covers.end.min(size));
    let piece = |(algorithm, expected): &(Algorithm, Digest)| Checksum {
        algorithm: algorithm.clone(),
        expected: expected.clone(),
        scope: ChecksumScope::Range(covers.start..end),
        resource: None,
        origin: ChecksumOrigin::Header,
        actual: None,
        verified_at: None,
    };
    let pieces: Vec<Checksum> = fetch.range_checks.usable(digests).iter().map(piece).collect();
    let keep = |job: &mut JobRecord| {
        job.content.ignores_content_digest = true;
        job.content.checksums = with_pieces(&job.content.checksums, pieces);
    };
    fetch
        .jobs
        .update(fetch.job, keep, Vec::new())
        .await
        .map_err(crate::halt::gone)?;
    fetch.range_checks.ignore();
    Ok(Opened::Read(None))
}
