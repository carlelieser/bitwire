//! A verified download whose checksum did not match: the first mismatch
//! starts the download over, a second fails the job (ARCHITECTURE §7.6).

use bw_core::bounded::Message;
use bw_core::checksum::{Checksum, ChecksumScope};
use bw_core::job::Event;
use bw_core::log::LogEvent;
use bw_core::ports::{JobRecord, RecordedFailure, StateWrite};
use bw_core::segment::SegmentMap;

use super::Attempt;
use super::finish::COMMAND;
use crate::actor::Halt;
use crate::halt::storage_halt;
use crate::jobs::Change;
use crate::progress::{Coverage, Progress};

impl Attempt<'_> {
    /// The first mismatch: drops the bytes and starts the download over.
    pub(super) async fn restart(&self, progress: &Progress, checksums: Vec<Checksum>) -> Halt {
        let empty_map = match progress.coverage() {
            Coverage::Blocks(map) => {
                SegmentMap::new(map.size())
                    .ok()
                    .map(|empty| StateWrite::PutSegmentMap {
                        resource: progress.resource,
                        map: empty.encode(),
                    })
            }
            Coverage::Prefix(_) => None,
        };
        let mismatched = checksums.iter().find(|checksum| checksum.is_mismatch());
        let mismatch = mismatched.map(|checksum| LogEvent::ChecksumMismatch {
            algorithm: checksum.algorithm.to_string(),
        });
        let change = Change {
            event: Event::DigestMismatch { has_restarted: false },
            command: COMMAND,
            edit: |job: &mut JobRecord| {
                // The next download is not checked yet; the count, not a
                // stored mismatch, says this one was the restart. The file
                // failed, so a server digest it ignored may have been right
                // and is checked again.
                job.checksums = checksums.into_iter().filter_map(unchecked).collect();
                job.ignores_content_digest = false;
                job.mismatch_restarts += 1;
                job.completed_bytes = 0;
            },
            extra: empty_map.into_iter().collect(),
            notes: mismatch.into_iter().collect(),
        };
        if self.shared.jobs.apply_change(self.id, change).await.is_err() {
            return Halt::Gone;
        }
        match self.shared.storage.discard(progress.part).await {
            Ok(()) => Halt::Restart,
            Err(error) => storage_halt(error),
        }
    }

    /// A second mismatch fails the job; the part stays for inspection and
    /// never takes the final name.
    pub(super) async fn reject(&self, progress: &Progress, checksums: Vec<Checksum>) -> Halt {
        let message = checksums
            .iter()
            .find(|checksum| checksum.scope == ChecksumScope::WholeFile && checksum.is_mismatch())
            .map(|checksum| Message::cut(mismatch_message(checksum)));
        let change = Change {
            event: Event::DigestMismatch { has_restarted: true },
            command: COMMAND,
            edit: |job: &mut JobRecord| {
                job.checksums = checksums;
                job.failure = message.map(RecordedFailure::said);
            },
            extra: Vec::new(),
            notes: Vec::new(),
        };
        if self.shared.jobs.apply_change(self.id, change).await.is_err() {
            return Halt::Gone;
        }
        match self.shared.storage.close(progress.part).await {
            Ok(()) => Halt::Gone,
            Err(error) => storage_halt(error),
        }
    }
}

/// A whole-file checksum as not yet hashed; a piece goes, since its bytes
/// are fetched and checked again.
fn unchecked(checksum: Checksum) -> Option<Checksum> {
    (checksum.scope == ChecksumScope::WholeFile).then_some(Checksum {
        actual: None,
        verified_at: None,
        ..checksum
    })
}

fn mismatch_message(checksum: &Checksum) -> String {
    let actual = checksum.actual.as_ref().map(bw_core::checksum::Digest::to_hex);
    format!(
        "the file's {} is {}, expected {}",
        checksum.algorithm,
        actual.unwrap_or_default(),
        checksum.expected.to_hex()
    )
}
