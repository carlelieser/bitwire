//! Checking one response against the digests it gives of its content
//! (`Content-Digest`, ARCHITECTURE §7.6). Every byte read is hashed,
//! claimed or not, and the verdict comes when the last byte the digests
//! cover is read; a response read only in part is not checked.

use std::ops::Range;
use std::sync::Arc;

use bw_core::checksum::{Algorithm, Digest};
use bw_core::ports::{ContentDigests, VerifyPort};
use bytes::Bytes;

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
pub(super) struct Mismatch {
    pub covers: Range<u64>,
    pub algorithm: Algorithm,
    pub actual: Digest,
}

impl ContentCheck {
    /// A check of the response starting at `position`; `None` when it gives
    /// no digest a verifier computes, or covers bytes from elsewhere.
    pub async fn start(
        verifiers: &[Arc<dyn VerifyPort>],
        digests: Option<&ContentDigests>,
        position: u64,
    ) -> Result<Option<Self>, Halt> {
        let Some(digests) = digests.filter(|digests| digests.covers.start == position) else {
            return Ok(None);
        };
        let mut algorithms: Vec<Algorithm> = Vec::new();
        for (algorithm, _) in &digests.digests {
            if !algorithms.contains(algorithm) {
                algorithms.push(algorithm.clone());
            }
        }
        let hashers = Hashers::new(verifiers, algorithms)
            .await
            .map_err(HasherFailure::halt)?;
        let check = Self {
            covers: digests.covers.clone(),
            expected: digests.digests.clone(),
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

    /// Whether every byte the digests cover was read by `position`.
    pub fn is_complete(&self, position: u64) -> bool {
        position >= self.covers.end
    }

    /// The first digest the bytes read fail; each algorithm must match
    /// every digest the response gives in it.
    pub async fn finish(mut self) -> Result<(), Mismatch> {
        self.hashers.update(std::mem::take(&mut self.batch)).await;
        let found = self.hashers.finish();
        let failed = found.into_iter().find(|(algorithm, actual)| {
            self.expected
                .iter()
                .any(|(expected, digest)| expected == algorithm && digest != actual)
        });
        match failed {
            Some((algorithm, actual)) => Err(Mismatch {
                covers: self.covers,
                algorithm,
                actual,
            }),
            None => Ok(()),
        }
    }
}
