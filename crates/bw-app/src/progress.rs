//! What a running job has written, between checkpoints (ARCHITECTURE §7.1).

use std::ops::Range;
use std::sync::Mutex;
use std::time::Instant;

use bw_core::ids::{JobId, ResourceId};
use bw_core::log::LogEntry;
use bw_core::path::PartHandle;
use bw_core::ports::StorageError;
use bw_core::segment::SegmentMap;
use tokio::sync::Notify;

use crate::live::{ConnectionInfo, ConnectionStatus};
use crate::written::Written;

/// Which bytes are written: blocks of a resource of known size, or a
/// prefix when the size is unknown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Coverage {
    Blocks(SegmentMap),
    Prefix(u64),
}

impl Coverage {
    pub fn completed_bytes(&self) -> u64 {
        match self {
            Self::Blocks(map) => map.completed_bytes(),
            Self::Prefix(end) => *end,
        }
    }

    /// Where the last range written ends; 0 when none is.
    pub fn claimed_end(&self) -> u64 {
        self.complete().last().map_or(0, |range| range.end)
    }

    /// The ranges written, in order.
    pub fn complete(&self) -> Vec<Range<u64>> {
        match self {
            Self::Blocks(map) => between(&map.missing(), map.size()),
            Self::Prefix(end) => std::iter::once(0..*end)
                .filter(|range| !range.is_empty())
                .collect(),
        }
    }

    /// Where the bytes written in order from the start end.
    pub fn prefix_end(&self) -> u64 {
        self.complete()
            .first()
            .filter(|range| range.start == 0)
            .map_or(0, |range| range.end)
    }

    /// The ranges still to fetch; a prefix runs to the open end.
    pub fn missing(&self, open_end: u64) -> Vec<Range<u64>> {
        match self {
            Self::Blocks(map) => map.missing(),
            Self::Prefix(end) => std::iter::once(*end..open_end).collect(),
        }
    }

    /// The bytes of blocks dropped after failing a per-chunk checksum.
    pub fn failed(&self) -> Vec<Range<u64>> {
        match self {
            Self::Blocks(map) => map.failed(),
            Self::Prefix(_) => Vec::new(),
        }
    }

    fn mark(&mut self, range: Range<u64>) {
        match self {
            Self::Blocks(map) => map.mark_complete(range),
            Self::Prefix(end) if range.start <= *end => *end = (*end).max(range.end),
            Self::Prefix(_) => {}
        }
    }

    /// Flags the blocks of `range`, whose bytes failed a per-chunk checksum.
    fn reject(&mut self, range: Range<u64>) {
        if let Self::Blocks(map) = self {
            map.mark_failed(range);
        }
    }
}

/// One running job's part and coverage, shared by its transfer, which
/// marks bytes as written, and the checkpointer, which makes them durable.
#[derive(Debug)]
pub(crate) struct Progress {
    pub job: JobId,
    pub resource: ResourceId,
    pub part: PartHandle,
    state: Mutex<Tracked>,
    /// Woken as bytes are written, for the hashing that follows them.
    wrote: Notify,
}

#[derive(Debug)]
struct Tracked {
    coverage: Coverage,
    /// What this attempt wrote, to the byte, so a block written in parts
    /// by several connections counts once all of it is.
    written: Written,
    is_dirty: bool,
    /// Bytes written since the last checkpoint, and its time, for the speed
    /// it reports. Counted apart from `coverage`, which grows a block at a time.
    fresh_bytes: u64,
    saved_at: Instant,
    /// A checkpoint failure the transfer must stop on.
    failure: Option<StorageError>,
    /// The connections as the transfer last measured them.
    links: Vec<ConnectionInfo>,
    /// The connection count the transfer aims for; `None` until it reports one.
    target: Option<usize>,
    /// Log entries for the next checkpoint to store.
    notes: Vec<LogEntry>,
}

/// What one checkpoint stores for a job.
pub(crate) struct Snapshot {
    pub coverage: Coverage,
    pub bytes_per_second: u64,
    /// Open connections, not counting those waiting out a backoff.
    pub connections: u32,
}

impl Progress {
    pub fn new(job: JobId, resource: ResourceId, part: PartHandle, coverage: Coverage, now: Instant) -> Self {
        let tracked = Tracked {
            coverage,
            written: Written::default(),
            is_dirty: false,
            fresh_bytes: 0,
            saved_at: now,
            failure: None,
            links: Vec::new(),
            target: None,
            notes: Vec::new(),
        };
        Self {
            job,
            resource,
            part,
            state: Mutex::new(tracked),
            wrote: Notify::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Tracked> {
        self.state.lock().expect("progress lock")
    }

    /// Records `range` as handed to storage, `fresh_bytes` of it just now;
    /// the next checkpoint syncs it.
    pub fn wrote(&self, range: Range<u64>, fresh_bytes: u64) {
        let mut tracked = self.lock();
        let run = tracked.written.add(range);
        tracked.coverage.mark(run);
        tracked.fresh_bytes += fresh_bytes;
        tracked.is_dirty = true;
        drop(tracked);
        self.wrote.notify_one();
    }

    /// Counts `fresh_bytes` written that do not count as on disk yet, for
    /// the speed the next checkpoint reports.
    pub fn count(&self, fresh_bytes: u64) {
        self.lock().fresh_bytes += fresh_bytes;
    }

    /// Flags the blocks of `claims`, whose bytes failed a per-chunk
    /// checksum and never counted; the next checkpoint stores the change.
    pub fn reject(&self, claims: &[Range<u64>]) {
        let mut tracked = self.lock();
        for claim in claims {
            tracked.coverage.reject(claim.clone());
        }
        tracked.is_dirty = true;
    }

    /// Completes once bytes were written since the last call returned.
    pub async fn written(&self) {
        self.wrote.notified().await;
    }

    pub fn coverage(&self) -> Coverage {
        self.lock().coverage.clone()
    }

    /// A changed count of open connections is news for the next checkpoint,
    /// though no byte moved.
    pub fn set_links(&self, links: Vec<ConnectionInfo>) {
        let mut tracked = self.lock();
        if open_count(&links) != open_count(&tracked.links) {
            tracked.is_dirty = true;
        }
        tracked.links = links;
    }

    pub fn links(&self) -> Vec<ConnectionInfo> {
        self.lock().links.clone()
    }

    pub fn set_target(&self, target: usize) {
        self.lock().target = Some(target);
    }

    pub fn target(&self) -> Option<usize> {
        self.lock().target
    }

    /// Keeps `entry` for the job's log until the next checkpoint.
    pub fn note(&self, entry: LogEntry) {
        let mut tracked = self.lock();
        tracked.notes.push(entry);
        tracked.is_dirty = true;
    }

    pub fn failure(&self) -> Option<StorageError> {
        self.lock().failure.clone()
    }

    /// The coverage to store, taken before the part is synced, so it never
    /// claims bytes the sync did not cover. `None` when nothing changed and
    /// `is_forced` is false.
    pub fn take_snapshot(&self, now: Instant, is_forced: bool) -> Option<Snapshot> {
        let mut tracked = self.lock();
        if !tracked.is_dirty && !is_forced {
            return None;
        }
        tracked.is_dirty = false;
        let elapsed = now.saturating_duration_since(tracked.saved_at).as_millis().max(1);
        let gained = std::mem::take(&mut tracked.fresh_bytes);
        let bytes_per_second = u64::try_from(u128::from(gained) * 1_000 / elapsed).unwrap_or(u64::MAX);
        tracked.saved_at = now;
        Some(Snapshot {
            coverage: tracked.coverage.clone(),
            bytes_per_second,
            connections: open_count(&tracked.links),
        })
    }

    /// The entries noted since they were last taken, oldest first.
    pub fn take_notes(&self) -> Vec<LogEntry> {
        std::mem::take(&mut self.lock().notes)
    }

    /// Gives back `notes` a failed batch took, ahead of any noted since.
    pub fn restore_notes(&self, notes: Vec<LogEntry>) {
        let mut tracked = self.lock();
        tracked.is_dirty = true;
        let newer = std::mem::replace(&mut tracked.notes, notes);
        tracked.notes.extend(newer);
    }

    /// A checkpoint failed: keep the changes for the next one, and stop
    /// the transfer.
    pub fn fail(&self, error: StorageError) {
        let mut tracked = self.lock();
        tracked.is_dirty = true;
        tracked.failure.get_or_insert(error);
    }
}

/// The gaps between `missing`, sorted ranges within `0..size`.
pub(crate) fn between(missing: &[Range<u64>], size: u64) -> Vec<Range<u64>> {
    let mut complete = Vec::new();
    let mut start = 0;
    for gap in missing {
        if gap.start > start {
            complete.push(start..gap.start);
        }
        start = gap.end;
    }
    if size > start {
        complete.push(start..size);
    }
    complete
}

/// Connections that are open, not waiting out a backoff.
fn open_count(links: &[ConnectionInfo]) -> u32 {
    let open = links
        .iter()
        .filter(|link| link.status != ConnectionStatus::Retrying);
    u32::try_from(open.count()).unwrap_or(u32::MAX)
}
