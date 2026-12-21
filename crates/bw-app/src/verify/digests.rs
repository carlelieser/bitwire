//! The hashes one attempt computes over its part, fed in order from its
//! start (ARCHITECTURE §7.6).

use std::sync::Arc;

use bw_core::checksum::{Algorithm, Checksum, ChecksumScope, Digest};
use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StoragePort, VerifyPort};

use super::hashers::{HasherFailure, Hashers, computing};

/// A part file and the storage that reads it.
pub(crate) struct PartFile<'a> {
    pub storage: &'a dyn StoragePort,
    pub part: &'a PartHandle,
}

/// One hasher per algorithm the checksums need, and how far they got.
pub(crate) struct Digests {
    hashers: Hashers,
    /// How much of the part is read and hashed at a time.
    chunk: u64,
    hashed: u64,
    /// Bytes they hashed were dropped since, so their digests are wrong.
    is_spoiled: bool,
}

impl Digests {
    /// Hashers for the whole-file checksums some verifier computes; the
    /// others are not enforced. A verifier that lists an algorithm and
    /// then makes no hasher for it fails the verification.
    pub async fn new(
        verifiers: &[Arc<dyn VerifyPort>],
        checksums: &[Checksum],
        chunk: u64,
    ) -> Result<Self, HasherFailure> {
        let hashers = Hashers::new(verifiers, enforced(verifiers, checksums)).await?;
        Ok(Self {
            hashers,
            chunk: chunk.max(1),
            hashed: 0,
            is_spoiled: false,
        })
    }

    /// Whether no checksum is enforced, so nothing needs hashing.
    pub fn is_empty(&self) -> bool {
        self.hashers.is_empty()
    }

    pub fn hashed(&self) -> u64 {
        self.hashed
    }

    pub fn chunk(&self) -> u64 {
        self.chunk
    }

    /// Spoils the digests when the part was dropped from `rewound_to` on,
    /// before where they got.
    pub fn rewind(&mut self, rewound_to: Option<u64>) {
        if rewound_to.is_some_and(|at| at < self.hashed) {
            self.is_spoiled = true;
        }
    }

    pub fn is_spoiled(&self) -> bool {
        self.is_spoiled
    }

    /// Whether these hashers compute every algorithm `checksums` needs,
    /// from bytes still on disk.
    pub fn covers(&self, verifiers: &[Arc<dyn VerifyPort>], checksums: &[Checksum]) -> bool {
        let computes_all = enforced(verifiers, checksums)
            .iter()
            .all(|algorithm| self.hashers.computes(algorithm));
        computes_all && !self.is_spoiled
    }

    /// Hashes the next chunk of the part before `end` on the blocking pool;
    /// false once the hashers reached `end`, or when no checksum is
    /// enforced, so nothing was read.
    pub async fn hash_chunk(&mut self, file: &PartFile<'_>, end: u64) -> Result<bool, StorageError> {
        if self.hashers.is_empty() || self.hashed >= end {
            return Ok(false);
        }
        let range = self.hashed..end.min(self.hashed.saturating_add(self.chunk));
        let bytes = file.storage.read_at(file.part, range.clone()).await?;
        self.hashers.update(vec![bytes]).await;
        self.hashed = range.end;
        Ok(true)
    }

    pub fn finish(self) -> Vec<(Algorithm, Digest)> {
        self.hashers.finish()
    }
}

/// Whether `found` has a digest for every checksum some verifier computes.
pub(super) fn is_covered(
    verifiers: &[Arc<dyn VerifyPort>],
    checksums: &[Checksum],
    found: &[(Algorithm, Digest)],
) -> bool {
    enforced(verifiers, checksums)
        .iter()
        .all(|algorithm| found.iter().any(|(hashed, _)| hashed == algorithm))
}

/// The algorithms of whole-file checksums that a verifier computes, once each.
fn enforced(verifiers: &[Arc<dyn VerifyPort>], checksums: &[Checksum]) -> Vec<Algorithm> {
    let mut algorithms: Vec<Algorithm> = Vec::new();
    let whole_file = checksums
        .iter()
        .filter(|checksum| checksum.scope == ChecksumScope::WholeFile);
    for checksum in whole_file {
        let is_computed = computing(verifiers, &checksum.algorithm).is_some();
        if is_computed && !algorithms.contains(&checksum.algorithm) {
            algorithms.push(checksum.algorithm.clone());
        }
    }
    algorithms
}
