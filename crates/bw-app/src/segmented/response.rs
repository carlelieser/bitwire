//! One response of a connection: its bytes claimed from the segment and
//! written as they arrive, and, for a checked response, counted once its
//! check passes.

use std::ops::Range;
use std::sync::Arc;

use bw_core::checksum::{ChecksumScope, with_pieces};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ByteStream, JobRecord, Retry, VerifyPort};
use bytes::Bytes;

use super::Fetch;
use super::content_check::{ContentCheck, Mismatch};
use super::range_checks::{Verdict, piece};
use super::received::Received;
use super::segment::Segment;
use crate::actor::Halt;
use crate::halt::{protocol_failure, storage_halt};
use crate::verify::computing;

/// One connection's task: its job's shared parts, its segment, and what it read.
pub(super) struct Connection<'a> {
    pub fetch: &'a Fetch,
    pub segment: &'a Segment,
    pub read: &'a Received,
}

impl Connection<'_> {
    /// Writes what this stream, delivering from `position`, is first to
    /// deliver, until the segment is done or the stream ends. The claims of
    /// a checked response count only once its last covered byte is read
    /// and its digests match.
    pub async fn copy(
        &self,
        mut stream: Box<dyn ByteStream>,
        mut position: u64,
        mut check: Option<ContentCheck>,
    ) -> Result<(), Halt> {
        loop {
            let Some(bytes) = stream.next_chunk().await.map_err(protocol_failure)? else {
                if let Some(check) = check.take() {
                    self.finish(check, position).await?;
                }
                return Ok(());
            };
            let length = bytes.len() as u64;
            self.read.add(length, self.fetch.clock.now());
            let claimed = self.segment.claim(position, length);
            let is_checked = check.is_some();
            self.write(&claimed, bytes.slice(within(&claimed, position)), is_checked)
                .await?;
            if let Some(check) = &mut check {
                check.read(bytes).await;
            }
            position += length;
            if let Some(complete) = check.take_if(|check| check.is_complete(position)) {
                self.judge(complete).await?;
            }
            if self.segment.is_done() {
                return Ok(());
            }
        }
    }

    /// Writes the claimed bytes and records them as written, or, for a
    /// checked response, holds them back. A claim that fails to write is
    /// not recorded, so its bytes count as missing.
    async fn write(&self, claimed: &Range<u64>, bytes: Bytes, is_checked: bool) -> Result<(), Halt> {
        if claimed.is_empty() {
            return Ok(());
        }
        let progress = &self.fetch.progress;
        if is_checked {
            self.read.hold(claimed.clone());
        }
        let written = self
            .fetch
            .storage
            .write_at(&progress.part, claimed.start, bytes)
            .await;
        self.segment.finished(claimed);
        written.map_err(storage_halt)?;
        let length = claimed.end - claimed.start;
        if is_checked {
            progress.count(length);
        } else {
            progress.wrote(claimed.clone(), length);
            self.read.settle(length);
        }
        progress
            .failure()
            .map_or(Ok(()), |error| Err(storage_halt(error)))
    }

    /// Judges a response whose stream ended at `position`. One that ended
    /// before the last byte its digests cover was cut short, like a
    /// dropped connection: its claims are fetched again, and it uses none
    /// of the content check's budget.
    async fn finish(&self, check: ContentCheck, position: u64) -> Result<(), Halt> {
        if check.is_open_ended() {
            return self.judge(check).await;
        }
        let message =
            format!("the server ended the response at byte {position}, before the end of its Content-Digest");
        Err(Halt::from(AdapterFailure::new(
            JobErrorKind::Network,
            Retry::Transient,
            message,
        )))
    }

    /// Counts the held claims once the response matches its digests, or
    /// once the job finds the digest itself wrong; otherwise drops them, to
    /// fetch again or to fail the job.
    async fn judge(&self, check: ContentCheck) -> Result<(), Halt> {
        let retry = match check.finish().await {
            Ok(()) => None,
            Err(mismatch) => match self.fetch.range_checks.judge(&mismatch) {
                Verdict::Ignore => None,
                Verdict::SameTwice if ignore(self.fetch, &mismatch).await? => None,
                Verdict::Refetch => Some((mismatch, Retry::Transient)),
                Verdict::SameTwice | Verdict::Fail => Some((mismatch, Retry::Fatal)),
            },
        };
        let Some((mismatch, retry)) = retry else {
            self.settle();
            return Ok(());
        };
        let failure = mismatch_failure(self.fetch, &mismatch, retry);
        Err(reject(self.fetch, self.read, failure))
    }

    /// Counts every claim still held back, unless the coordinator took
    /// them to fetch again first.
    fn settle(&self) {
        for claim in self.read.take_unchecked() {
            let length = claim.end - claim.start;
            self.fetch.progress.wrote(claim, 0);
            self.read.settle(length);
        }
    }
}

/// Ignores the server's content digests from now on, when the job has a
/// whole-file checksum a verifier computes to still catch a bad file:
/// stored with the piece that shows why before any byte under the ignore
/// counts. Without one the same bad copy served twice, by a cache say,
/// would pass, so the job fails instead.
async fn ignore(fetch: &Fetch, mismatch: &Mismatch) -> Result<bool, Halt> {
    let mut is_ignored = false;
    let piece = piece(mismatch);
    let keep = |job: &mut JobRecord| {
        is_ignored = has_whole_file_check(job, &fetch.verifiers);
        if is_ignored {
            job.ignores_content_digest = true;
            job.checksums = with_pieces(&job.checksums, vec![piece]);
        }
    };
    fetch
        .jobs
        .update(fetch.job, keep, Vec::new())
        .await
        .map_err(|_| Halt::Gone)?;
    if is_ignored {
        fetch.range_checks.ignored(mismatch);
    } else {
        fetch.range_checks.failed(mismatch);
    }
    Ok(is_ignored)
}

fn has_whole_file_check(job: &JobRecord, verifiers: &[Arc<dyn VerifyPort>]) -> bool {
    job.checksums.iter().any(|checksum| {
        checksum.scope == ChecksumScope::WholeFile && computing(verifiers, &checksum.algorithm).is_some()
    })
}

/// Where `claimed` lies in the chunk read at `position`.
fn within(claimed: &Range<u64>, position: u64) -> Range<usize> {
    if claimed.is_empty() {
        return 0..0;
    }
    let offset = |at: u64| usize::try_from(at - position).expect("within the chunk");
    offset(claimed.start)..offset(claimed.end)
}

/// Drops the claims of a response that failed its content digest, so they
/// alone are fetched again, and flags their blocks.
fn reject(fetch: &Fetch, read: &Received, failure: AdapterFailure) -> Halt {
    let claims = read.take_unchecked();
    fetch.progress.reject(&claims);
    read.reject(claims);
    Halt::from(failure)
}

fn mismatch_failure(fetch: &Fetch, mismatch: &Mismatch, retry: Retry) -> AdapterFailure {
    let host = match &fetch.source.locator {
        Locator::Url(url) => url.host_str().unwrap_or("the server"),
        _ => "the source",
    };
    let message = format!(
        "bytes {}-{} from {host} hash to {} {}, not the Content-Digest the server sent",
        mismatch.covers.start,
        mismatch.covers.end - 1,
        mismatch.algorithm,
        mismatch.actual.to_hex(),
    );
    AdapterFailure::new(JobErrorKind::ChecksumMismatch, retry, message)
}
