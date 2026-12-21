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
        } else if self.has_progressed() {
            ConnectionStatus::Downloading
        } else {
            ConnectionStatus::Connecting
        }
    }

    /// Its stream delivered bytes before it ended, and they were kept.
    pub fn has_progressed(&self) -> bool {
        self.read.bytes() > 0 && self.read.rejected().is_none()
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
    let opened = Opened {
        stream,
        position: range.start,
    };
    copy(&fetch, &segment, opened, &read).await
}

/// A stream and the offset of the first byte it delivers: where the request
/// asked to start, though other streams on the segment may since have
/// written past it.
struct Opened {
    stream: Box<dyn ByteStream>,
    position: u64,
}

/// Writes what this stream is first to deliver, until the segment is done
/// or the stream ends. A response that gives digests of its content is
/// checked once its last byte is read.
async fn copy(fetch: &Fetch, segment: &Segment, opened: Opened, read: &Received) -> Result<(), Halt> {
    let Opened {
        mut stream,
        mut position,
    } = opened;
    let digests = stream.content_digests();
    let mut check = ContentCheck::start(&fetch.verifiers, digests, position).await?;
    loop {
        let Some(bytes) = stream.next_chunk().await.map_err(protocol_failure)? else {
            return ended(fetch, segment);
        };
        let length = bytes.len() as u64;
        read.add(length, fetch.clock.now());
        let claimed = segment.claim(position, length);
        write(fetch, segment, &claimed, bytes.slice(within(&claimed, position))).await?;
        if let Some(check) = &mut check {
            check.read(bytes).await;
        }
        position += length;
        if let Some(complete) = check.take_if(|check| check.is_complete(position)) {
            complete
                .finish()
                .await
                .map_err(|mismatch| reject(fetch, read, &mismatch))?;
        }
        if segment.is_done() {
            return Ok(());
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

/// Writes the claimed bytes and records them as written. A claim that fails
/// to write stays unfinished, so no later write marks its bytes as on disk.
async fn write(fetch: &Fetch, segment: &Segment, claimed: &Range<u64>, bytes: Bytes) -> Result<(), Halt> {
    if claimed.is_empty() {
        return Ok(());
    }
    let progress = &fetch.progress;
    fetch
        .storage
        .write_at(&progress.part, claimed.start, bytes)
        .await
        .map_err(storage_halt)?;
    let fresh_bytes = claimed.end - claimed.start;
    progress.wrote(segment.first..segment.written(claimed), fresh_bytes);
    progress
        .failure()
        .map_or(Ok(()), |error| Err(storage_halt(error)))
}

/// Drops the bytes of a response that failed its content digest, so they
/// are fetched again: the range retries like a failed connection.
fn reject(fetch: &Fetch, read: &Received, mismatch: &Mismatch) -> Halt {
    let refetch = fetch.progress.reject(mismatch.covers.clone());
    read.reject(refetch);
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
    Halt::from(AdapterFailure::new(
        JobErrorKind::ChecksumMismatch,
        Retry::Transient,
        message,
    ))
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
