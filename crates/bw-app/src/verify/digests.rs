//! The hashes one attempt computes over its part, fed in order from its
//! start (ARCHITECTURE §7.6).

use std::sync::Arc;

use bw_core::checksum::{Algorithm, Checksum, ChecksumScope, Digest};
use bw_core::path::PartHandle;
use bw_core::ports::{Hasher, StorageError, StoragePort, VerifyPort};

/// How much of the part is read and hashed at a time.
pub(super) const CHUNK: u64 = 4 * 1024 * 1024;

/// One hasher per algorithm the checksums need, and how far they got.
pub(crate) struct Digests {
    hashers: Vec<(Algorithm, Box<dyn Hasher>)>,
    hashed: u64,
}

impl Digests {
    /// Hashers for the whole-file checksums some verifier computes; the
    /// others are not enforced.
    pub async fn new(verifiers: &[Arc<dyn VerifyPort>], checksums: &[Checksum]) -> Self {
        let mut hashers: Vec<(Algorithm, Box<dyn Hasher>)> = Vec::new();
        for algorithm in enforced(verifiers, checksums) {
            let verifier = verifiers
                .iter()
                .find(|verifier| verifier.algorithms().contains(&algorithm));
            let hasher = match verifier {
                Some(verifier) => verifier.hasher(&algorithm).await.ok(),
                None => None,
            };
            if let Some(hasher) = hasher {
                hashers.push((algorithm, hasher));
            }
        }
        Self { hashers, hashed: 0 }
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

    /// Hashes the part's bytes from where the hashers got to up to `end`,
    /// a chunk at a time on the blocking pool; `on_chunk` hears how far
    /// they got. Reads nothing when no checksum is enforced.
    pub async fn hash_to(
        mut self,
        storage: &dyn StoragePort,
        part: &PartHandle,
        end: u64,
        mut on_chunk: impl FnMut(u64),
    ) -> Result<Self, StorageError> {
        while !self.hashers.is_empty() && self.hashed < end {
            let range = self.hashed..end.min(self.hashed.saturating_add(CHUNK));
            let bytes = storage.read_at(part, range.clone()).await?;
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
            on_chunk(self.hashed);
        }
        Ok(self)
    }

    pub fn finish(self) -> Vec<(Algorithm, Digest)> {
        self.hashers
            .into_iter()
            .map(|(algorithm, hasher)| (algorithm, hasher.finish()))
            .collect()
    }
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
