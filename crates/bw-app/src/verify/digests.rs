//! The hashes one attempt computes over its part, fed in order from its
//! start (ARCHITECTURE §7.6).

use std::sync::Arc;

use bw_core::checksum::{Algorithm, Checksum, ChecksumScope, Digest};
use bw_core::job::JobErrorKind;
use bw_core::path::PartHandle;
use bw_core::ports::{AdapterFailure, Hasher, Retry, StorageError, StoragePort, VerifyError, VerifyPort};

use crate::actor::Halt;

/// How much of the part is read and hashed at a time.
pub(super) const CHUNK: u64 = 4 * 1024 * 1024;

/// A part file and the storage that reads it.
pub(crate) struct PartFile<'a> {
    pub storage: &'a dyn StoragePort,
    pub part: &'a PartHandle,
}

/// A verifier that computes `algorithm` made no hasher for it.
#[derive(Debug)]
pub(crate) struct HasherFailure {
    pub algorithm: Algorithm,
    pub error: VerifyError,
}

impl HasherFailure {
    /// Fails the job: a checksum that cannot be computed is not skipped.
    pub fn halt(self) -> Halt {
        let message = format!("could not hash the file with {}: {}", self.algorithm, self.error);
        Halt::from(AdapterFailure::new(
            JobErrorKind::PluginFault,
            Retry::Fatal,
            message,
        ))
    }
}

/// One hasher per algorithm the checksums need, and how far they got.
pub(crate) struct Digests {
    hashers: Vec<(Algorithm, Box<dyn Hasher>)>,
    hashed: u64,
}

impl Digests {
    /// Hashers for the whole-file checksums some verifier computes; the
    /// others are not enforced. A verifier that lists an algorithm and
    /// then makes no hasher for it fails the verification.
    pub async fn new(
        verifiers: &[Arc<dyn VerifyPort>],
        checksums: &[Checksum],
    ) -> Result<Self, HasherFailure> {
        let mut hashers: Vec<(Algorithm, Box<dyn Hasher>)> = Vec::new();
        for algorithm in enforced(verifiers, checksums) {
            let verifier = verifiers
                .iter()
                .find(|verifier| verifier.algorithms().contains(&algorithm));
            let Some(verifier) = verifier else { continue };
            match verifier.hasher(&algorithm).await {
                Ok(hasher) => hashers.push((algorithm, hasher)),
                Err(error) => return Err(HasherFailure { algorithm, error }),
            }
        }
        Ok(Self { hashers, hashed: 0 })
    }

    /// Whether no checksum is enforced, so nothing needs hashing.
    pub fn is_empty(&self) -> bool {
        self.hashers.is_empty()
    }

    pub fn hashed(&self) -> u64 {
        self.hashed
    }

    /// Whether these hashers compute every algorithm `checksums` needs.
    pub fn covers(&self, verifiers: &[Arc<dyn VerifyPort>], checksums: &[Checksum]) -> bool {
        enforced(verifiers, checksums)
            .iter()
            .all(|algorithm| self.hashers.iter().any(|(hashed, _)| hashed == algorithm))
    }

    /// Hashes the next chunk of the part before `end` on the blocking pool;
    /// false once the hashers reached `end`, or when no checksum is
    /// enforced, so nothing was read.
    pub async fn hash_chunk(&mut self, file: &PartFile<'_>, end: u64) -> Result<bool, StorageError> {
        if self.hashers.is_empty() || self.hashed >= end {
            return Ok(false);
        }
        let range = self.hashed..end.min(self.hashed.saturating_add(CHUNK));
        let bytes = file.storage.read_at(file.part, range.clone()).await?;
        let mut hashers = std::mem::take(&mut self.hashers);
        let hashing = tokio::task::spawn_blocking(move || {
            for (_, hasher) in &mut hashers {
                hasher.update(&bytes);
            }
            hashers
        });
        self.hashers = hashing
            .await
            .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()));
        self.hashed = range.end;
        Ok(true)
    }

    pub fn finish(self) -> Vec<(Algorithm, Digest)> {
        self.hashers
            .into_iter()
            .map(|(algorithm, hasher)| (algorithm, hasher.finish()))
            .collect()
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
        let is_computed = verifiers
            .iter()
            .any(|verifier| verifier.algorithms().contains(&checksum.algorithm));
        if is_computed && !algorithms.contains(&checksum.algorithm) {
            algorithms.push(checksum.algorithm.clone());
        }
    }
    algorithms
}
