//! Several connections per job, each fetching its own range; a connection
//! that finishes takes the second half of the largest range still being
//! fetched (ARCHITECTURE §7.2).

use std::ops::Range;
use std::sync::{Arc, Mutex};

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ByteStream, ProtocolPort, Retry, StoragePort};
use bw_core::request::{RangeRequest, RequestContext, SourceRef};
use bw_core::segment::split;
use bw_core::validator::Validator;
use tokio::task::JoinSet;

use crate::actor::Halt;
use crate::halt::{protocol_failure, storage_halt};
use crate::progress::Progress;

/// What every connection of one job shares.
pub(crate) struct Fetch {
    pub protocol: Arc<dyn ProtocolPort>,
    pub storage: Arc<dyn StoragePort>,
    pub progress: Arc<Progress>,
    pub source: SourceRef,
    pub validator: Option<Validator>,
    /// Whether a range must arrive whole; false when the size is unknown.
    pub is_sized: bool,
}

/// One connection's range. The connection moves the start as it claims
/// bytes; a split moves the end.
struct Segment {
    first: u64,
    rest: Mutex<Range<u64>>,
}

impl Segment {
    fn new(range: Range<u64>) -> Self {
        Self {
            first: range.start,
            rest: Mutex::new(range),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Range<u64>> {
        self.rest.lock().expect("segment lock")
    }

    fn remaining(&self) -> Range<u64> {
        self.lock().clone()
    }

    /// Takes up to `length` bytes from the start; empty once the segment is done.
    fn claim(&self, length: u64) -> Range<u64> {
        let mut rest = self.lock();
        let end = rest.start.saturating_add(length).min(rest.end);
        let claimed = rest.start..end;
        rest.start = end;
        claimed
    }

    /// Gives away the second half of what is left, if both halves are big enough.
    fn give_away(&self, min_segment: u64) -> Option<Range<u64>> {
        let mut rest = self.lock();
        let (keep, give) = split(&rest, min_segment)?;
        *rest = keep;
        Some(give)
    }
}

/// The running connections of one attempt.
pub(crate) struct Connections {
    fetch: Arc<Fetch>,
    min_segment: u64,
    segments: Vec<Arc<Segment>>,
    tasks: JoinSet<Result<(), Halt>>,
}

impl Connections {
    pub fn new(fetch: Fetch, min_segment: u64) -> Self {
        Self {
            fetch: Arc::new(fetch),
            min_segment,
            segments: Vec::new(),
            tasks: JoinSet::new(),
        }
    }

    pub fn open(&mut self, range: Range<u64>) {
        let segment = Arc::new(Segment::new(range));
        self.segments.push(Arc::clone(&segment));
        self.tasks.spawn(connection(Arc::clone(&self.fetch), segment));
    }

    /// The next connection to end; `None` once all have.
    pub async fn next(&mut self) -> Option<Result<(), Halt>> {
        let joined = self.tasks.join_next().await?;
        // Tasks are only cancelled by `close`, so an error here is a panic; it propagates.
        Some(joined.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic())))
    }

    /// Hands half of the largest remaining range to a new connection.
    pub fn steal(&mut self) {
        self.segments.retain(|segment| !segment.remaining().is_empty());
        let largest = self.segments.iter().max_by_key(|segment| {
            let rest = segment.remaining();
            rest.end - rest.start
        });
        if let Some(range) = largest.and_then(|segment| segment.give_away(self.min_segment)) {
            self.open(range);
        }
    }

    /// Stops every connection and waits until none can still write.
    pub async fn close(mut self) {
        self.tasks.shutdown().await;
    }
}

async fn connection(fetch: Arc<Fetch>, segment: Arc<Segment>) -> Result<(), Halt> {
    let range = segment.remaining();
    let request = RangeRequest {
        source: fetch.source.clone(),
        context: RequestContext::default(),
        range: range.clone(),
        validator: (range.start > 0).then(|| fetch.validator.clone()).flatten(),
    };
    let stream = fetch.protocol.open(request).await.map_err(protocol_failure)?;
    copy(&fetch, &segment, stream).await
}

/// Writes the stream until the segment is done or the stream ends.
async fn copy(fetch: &Fetch, segment: &Segment, mut stream: Box<dyn ByteStream>) -> Result<(), Halt> {
    loop {
        let Some(bytes) = stream.next_chunk().await.map_err(protocol_failure)? else {
            return ended(fetch, segment);
        };
        let claimed = segment.claim(bytes.len() as u64);
        if claimed.is_empty() {
            return Ok(());
        }
        let length = usize::try_from(claimed.end - claimed.start).expect("a claim fits in its chunk");
        let progress = &fetch.progress;
        fetch
            .storage
            .write_at(&progress.part, claimed.start, bytes.slice(..length))
            .await
            .map_err(storage_halt)?;
        progress.wrote(segment.first..claimed.end);
        if let Some(error) = progress.failure() {
            return Err(storage_halt(error));
        }
    }
}

/// A stream may end early only when the size is unknown.
fn ended(fetch: &Fetch, segment: &Segment) -> Result<(), Halt> {
    let rest = segment.remaining();
    if !fetch.is_sized || rest.is_empty() {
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
