//! Checksum verification (F-4.1, ARCHITECTURE §7.6): the part is hashed as
//! its bytes arrive in order, the rest once the last byte is on disk, and
//! the file is placed only when every checksum a verifier computes matches.

mod digests;
mod prefix;

use std::sync::Arc;

use bw_core::checksum::{Algorithm, Checksum, ChecksumScope, Digest};
use bw_core::ports::DomainEvent;
use bw_core::time::Timestamp;

pub(crate) use self::digests::Digests;
pub(crate) use self::prefix::Prefix;
use crate::actor::Halt;
use crate::halt::storage_halt;
use crate::progress::{Coverage, Progress};
use crate::transfer::Attempt;

/// What hashing the whole file found.
pub(crate) struct Verdict {
    /// The job's checksums with the digests found and, for matches, the time.
    pub checksums: Vec<Checksum>,
    pub is_mismatch: bool,
    /// An earlier download of this job did not match either.
    pub has_restarted: bool,
}

impl Attempt<'_> {
    /// Starts hashing what the transfer writes in order, for `checksums`.
    pub(crate) async fn start_hashing(&self, progress: &Arc<Progress>, checksums: &[Checksum]) -> Prefix {
        let digests = Digests::new(&self.shared.verifiers, checksums).await;
        Prefix::start(Arc::clone(&self.shared.storage), Arc::clone(progress), digests)
    }

    /// Hashes what the transfer has not, and compares. Checksums changed
    /// during the transfer are hashed from the start.
    pub(crate) async fn verify(&mut self, progress: &Progress, prefix: Prefix) -> Result<Verdict, Halt> {
        let job = self.shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        let verifiers = &self.shared.verifiers;
        let mut digests = prefix.stop().await.map_err(storage_halt)?;
        if !digests.covers(verifiers, &job.checksums) {
            digests = Digests::new(verifiers, &job.checksums).await;
        }
        let coverage = progress.coverage();
        let end = coverage.completed_bytes();
        let shared = self.shared;
        let publish = |hashed: u64| {
            shared.jobs.events.publish(verifying(progress, &coverage, hashed));
        };
        let hashing = digests.hash_to(&*shared.storage, &progress.part, end, publish);
        let found = self.until_stopped(hashing).await?.map_err(storage_halt)?.finish();
        let has_restarted = job.checksums.iter().any(Checksum::is_mismatch);
        let checksums = checked(job.checksums, &found, shared.jobs.clock.wall());
        Ok(Verdict {
            is_mismatch: checksums.iter().any(Checksum::is_mismatch),
            checksums,
            has_restarted,
        })
    }
}

/// The progress event for `hashed` bytes verified of the file.
fn verifying(progress: &Progress, coverage: &Coverage, hashed: u64) -> DomainEvent {
    DomainEvent::JobProgress {
        job: progress.job,
        completed_bytes: coverage.completed_bytes(),
        total_bytes: match coverage {
            Coverage::Blocks(map) => Some(map.size()),
            Coverage::Prefix(_) => None,
        },
        bytes_per_second: 0,
        connections: 0,
        verified_bytes: Some(hashed),
    }
}

/// `checksums` with what hashing found: each one hashed gets the digest
/// computed, and a match also the time. The rest stay as they were.
fn checked(checksums: Vec<Checksum>, found: &[(Algorithm, Digest)], now: Timestamp) -> Vec<Checksum> {
    let digest_of = |checksum: &Checksum| {
        found
            .iter()
            .find(|(algorithm, _)| *algorithm == checksum.algorithm)
            .map(|(_, digest)| digest.clone())
    };
    checksums
        .into_iter()
        .map(
            |checksum| match digest_of(&checksum).filter(|_| checksum.scope == ChecksumScope::WholeFile) {
                Some(actual) => Checksum {
                    verified_at: (actual == checksum.expected).then_some(now),
                    actual: Some(actual),
                    ..checksum
                },
                None => checksum,
            },
        )
        .collect()
}
