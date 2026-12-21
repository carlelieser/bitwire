//! One connection: the range requests it makes for its segment.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_core::request::{RangeRequest, RequestContext};

use super::Fetch;
use super::content_check::ContentCheck;
use super::received::Received;
use super::response::Connection;
use super::segment::Segment;
use crate::actor::Halt;
use crate::halt::protocol_failure;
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
