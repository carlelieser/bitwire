//! Checksum verification (F-4.1, ARCHITECTURE §7.6): the part is hashed as
//! its bytes arrive in order, the rest once the last byte is on disk, and
//! the file is placed only when every checksum a verifier computes matches.

mod digests;
mod hashers;
mod prefix;

use std::sync::Arc;

use bw_core::checksum::{Algorithm, Checksum, ChecksumScope, Digest};
use bw_core::ports::{DomainEvent, JobRecord, StorageError};
use bw_core::time::Timestamp;
use tokio::sync::MutexGuard;

pub(crate) use self::digests::Digests;
use self::digests::{PartFile, is_covered};
pub(crate) use self::hashers::{HasherFailure, Hashers, computing};
pub(crate) use self::prefix::Prefix;
use crate::actor::Halt;
use crate::engine::Shared;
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

impl<'a> Attempt<'a> {
    /// Starts hashing what the transfer writes in order, for `checksums`.
    pub(crate) async fn start_hashing(
        &self,
        progress: &Arc<Progress>,
        checksums: &[Checksum],
    ) -> Result<Prefix, Halt> {
        let digests = hashers_for(self.shared, checksums).await?;
        let storage = Arc::clone(&self.shared.storage);
        Ok(Prefix::start(storage, Arc::clone(progress), digests))
    }

    /// Hashes what the transfer has not, then judges the job's checksums
    /// as they are once hashing ends. The judgement is made holding
    /// `Shared::placing`, returned for the caller to hold until the verdict
    /// is stored, so no `job.update` slips in between. A checksum changed
    /// meanwhile in an algorithm not hashed has the file hashed again.
    pub(crate) async fn verify(
        &mut self,
        progress: &Progress,
        prefix: Prefix,
    ) -> Result<(Verdict, MutexGuard<'a, ()>), Halt> {
        let shared = self.shared;
        let verifiers = &shared.verifiers;
        let mut digests = self.until_stopped(prefix.stop()).await?.map_err(storage_halt)?;
        let job = shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        if !digests.covers(verifiers, &job.checksums) {
            digests = hashers_for(shared, &job.checksums).await?;
        }
        loop {
            let hashing = hash_rest(shared, progress, digests);
            let found = self.until_stopped(hashing).await?.map_err(storage_halt)?.finish();
            // A job that judges its file may wait for a removal's unmark
            // holding this, so a stop ends the wait for it.
            let placing = self.until_stopped(shared.placing.lock()).await?;
            let job = shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
            if is_covered(verifiers, &job.checksums, &found) {
                return Ok((verdict(job, &found, shared.jobs.clock.wall()), placing));
            }
            drop(placing);
            digests = hashers_for(shared, &job.checksums).await?;
        }
    }
}

async fn hashers_for(shared: &Shared, checksums: &[Checksum]) -> Result<Digests, Halt> {
    let chunk = shared.settings.get().tuning.hash_chunk;
    Digests::new(&shared.verifiers, checksums, chunk)
        .await
        .map_err(HasherFailure::halt)
}

fn verdict(job: JobRecord, found: &[(Algorithm, Digest)], now: Timestamp) -> Verdict {
    let checksums = checked(job.checksums, found, now);
    let is_mismatch = checksums
        .iter()
        .any(|checksum| checksum.scope == ChecksumScope::WholeFile && checksum.is_mismatch());
    Verdict {
        is_mismatch,
        checksums,
        has_restarted: job.mismatch_restarts > 0,
    }
}

/// Hashes the part from where `digests` got to up to its end, publishing
/// where it starts and how far each chunk got.
async fn hash_rest(
    shared: &Shared,
    progress: &Progress,
    mut digests: Digests,
) -> Result<Digests, StorageError> {
    let coverage = progress.coverage();
    let end = coverage.completed_bytes();
    let file = PartFile {
        storage: &*shared.storage,
        part: &progress.part,
    };
    // Starts from what hashing during the transfer got to, not from the
    // count an earlier verification ended on.
    loop {
        let event = verifying(progress, &coverage, digests.hashed());
        shared.jobs.events.publish(event);
        if !digests.hash_chunk(&file, end).await? {
            break;
        }
    }
    Ok(digests)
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
