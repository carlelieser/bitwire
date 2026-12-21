//! One connection: a range request whose bytes are claimed from a segment
//! and written as they arrive.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ByteStream, Retry};
use bw_core::request::{RangeRequest, RequestContext};
use bytes::Bytes;

use super::Fetch;
use super::content_check::{ContentCheck, Mismatch};
use super::range_checks::Verdict;
use super::received::Received;
use super::segment::Segment;
use crate::actor::Halt;
use crate::halt::{protocol_failure, storage_halt};
use crate::live::ConnectionStatus;

/// What the coordinator knows about a running connection.
#[derive(Debug)]
pub(super) struct Link {
    pub segment: Arc<Segment>,
    pub read: Arc<Received>,
    pub opened_at: Instant,
    /// `read` at the last sample, and the speed since the one before.
    pub sampled: u64,
    pub bytes_per_second: u64,
    pub slow_since: Option<Instant>,
    /// Its range went to another connection; it ends at its next chunk.
    pub is_retired: bool,
    /// It races another connection over the same segment.
    pub is_racer: bool,
    /// How often its range was retried before it opened.
    pub retries: u32,
}

impl Link {
    pub fn new(segment: Arc<Segment>, opened_at: Instant, is_racer: bool) -> Self {
        Self {
            segment,
            read: Arc::new(Received::new(opened_at)),
            opened_at,
            sampled: 0,
            bytes_per_second: 0,
            slow_since: None,
            is_retired: false,
            is_racer,
            retries: 0,
        }
    }

    /// Stalled once nothing has arrived for `stall_after`, counted from the
    /// request until the first byte.
    pub fn status(&self, now: Instant, stall_after: Duration) -> ConnectionStatus {
        if now.saturating_duration_since(self.read.last_at()) >= stall_after {
            ConnectionStatus::Stalled
        } else if self.read.bytes() > 0 {
            ConnectionStatus::Downloading
        } else {
            ConnectionStatus::Connecting
        }
    }

    /// Bytes it fetched count as on disk: they were written, and passed
    /// any check of their response.
    pub fn has_progressed(&self) -> bool {
        self.read.settled() > 0
    }
}

pub(super) async fn run(fetch: Arc<Fetch>, segment: Arc<Segment>, read: Arc<Received>) -> Result<(), Halt> {
    let range = segment.remaining();
    // A racer that starts after the last bytes were claimed has nothing to ask for.
    if range.is_empty() {
        return Ok(());
    }
    let request = RangeRequest {
        source: fetch.source.clone(),
        context: RequestContext::default(),
        options: fetch.options.clone(),
        range: range.clone(),
        validator: (range.start > 0).then(|| fetch.validator.clone()).flatten(),
    };
    let stream = fetch.protocol.open(request).await.map_err(protocol_failure)?;
    let check = ContentCheck::start(&fetch, stream.content_digests(), &range).await?;
    read.set_checking(check.is_some());
    let connection = Connection {
        fetch: &fetch,
        segment: &segment,
        read: &read,
    };
    connection.copy(stream, range.start, check).await
}

/// One connection's task: its job's shared parts, its segment, and what it read.
struct Connection<'a> {
    fetch: &'a Fetch,
    segment: &'a Segment,
    read: &'a Received,
}

impl Connection<'_> {
    /// Writes what this stream, delivering from `position`, is first to
    /// deliver, until the segment is done or the stream ends. The claims of
    /// a checked response count only once its last covered byte is read
    /// and its digests match.
    async fn copy(
        &self,
        mut stream: Box<dyn ByteStream>,
        mut position: u64,
        mut check: Option<ContentCheck>,
    ) -> Result<(), Halt> {
        loop {
            let Some(bytes) = stream.next_chunk().await.map_err(protocol_failure)? else {
                if let Some(check) = check.take() {
                    self.judge(check).await?;
                }
                return ended(self.fetch, self.segment);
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

    /// Counts the held claims once the response matches its digests, or
    /// once the job finds the digest itself wrong; otherwise drops them, to
    /// fetch again or to fail the job.
    async fn judge(&self, check: ContentCheck) -> Result<(), Halt> {
        self.read.set_checking(false);
        let retry = match check.finish().await {
            Ok(()) => None,
            Err(mismatch) => match self.fetch.range_checks.judge(&mismatch) {
                Verdict::Ignore => None,
                Verdict::Refetch => Some((mismatch, Retry::Transient)),
                Verdict::Fail => Some((mismatch, Retry::Fatal)),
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

/// A stream may end early only when the size is unknown.
fn ended(fetch: &Fetch, segment: &Segment) -> Result<(), Halt> {
    let rest = segment.remaining();
    if fetch.size.is_none() || rest.is_empty() {
        return Ok(());
    }
    let message = format!(
        "the server closed the range at byte {} of {}",
        rest.start, rest.end
    );
    Err(Halt::from(AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        message,
    )))
}
