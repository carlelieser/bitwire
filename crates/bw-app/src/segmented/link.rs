//! One connection: a range request whose bytes are claimed from a segment
//! and written as they arrive.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ByteStream, Retry};
use bw_core::request::{RangeRequest, RequestContext};

use super::Fetch;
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

    /// Its stream delivered bytes before it ended.
    pub fn has_progressed(&self) -> bool {
        self.read.bytes() > 0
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
/// or the stream ends.
async fn copy(fetch: &Fetch, segment: &Segment, opened: Opened, read: &Received) -> Result<(), Halt> {
    let Opened {
        mut stream,
        mut position,
    } = opened;
    loop {
        let Some(bytes) = stream.next_chunk().await.map_err(protocol_failure)? else {
            return ended(fetch, segment);
        };
        let length = bytes.len() as u64;
        read.add(length, fetch.clock.now());
        let claimed = segment.claim(position, length);
        position += length;
        if !claimed.is_empty() {
            let slice = usize::try_from(claimed.start - (position - length)).expect("within the chunk")
                ..usize::try_from(claimed.end - (position - length)).expect("within the chunk");
            let progress = &fetch.progress;
            // A claim that fails to write stays unfinished, so no later write
            // marks its bytes as on disk.
            fetch
                .storage
                .write_at(&progress.part, claimed.start, bytes.slice(slice))
                .await
                .map_err(storage_halt)?;
            let fresh_bytes = claimed.end - claimed.start;
            progress.wrote(segment.first..segment.written(&claimed), fresh_bytes);
            if let Some(error) = progress.failure() {
                return Err(storage_halt(error));
            }
        }
        if segment.is_done() {
            return Ok(());
        }
    }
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
