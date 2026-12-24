//! The limiter on its own, through what the engine uses of it: a change to
//! one job's limit leaves every other job's credit and waiting pieces
//! alone.

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ids::{AdapterId, JobId, QueueId, ResourceId, SourceId};
use bw_core::job::State;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ByteStream, ClockPort, ContentDigests, JobRecord, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::time::Timestamp;
use bw_testkit::fakes::PausedClock;
use bytes::Bytes;
use tokio::sync::watch;
use url::Url;

use super::{Bandwidth, Paced};
use crate::Settings;
use crate::caps::ConnectionCaps;
use crate::gateway::{Ask, Gateway};

const CHUNK: usize = 4 * 1024;
const LENGTH: u64 = 640_000;
const QUEUE_LIMIT: u64 = 64_000;
/// Changes to the other job's limit, each made while a piece waits.
const CHANGES: usize = 20;
/// Longer than any wait here.
const PATIENCE: Duration = Duration::from_secs(3_600);

/// Tokio's paused clock, telling the test each time a piece starts to wait.
#[derive(Default)]
struct CountingClock {
    inner: PausedClock,
    sleeps: watch::Sender<u64>,
}

#[async_trait]
impl ClockPort for CountingClock {
    fn now(&self) -> std::time::Instant {
        self.inner.now()
    }

    fn wall(&self) -> Timestamp {
        self.inner.wall()
    }

    fn since_boot(&self) -> Duration {
        self.inner.since_boot()
    }

    async fn sleep(&self, duration: Duration) {
        self.sleeps.send_modify(|count| *count += 1);
        self.inner.sleep(duration).await;
    }
}

/// A source that sends any range at once, a chunk at a time.
struct AtOnce;

struct Chunks {
    left: u64,
}

#[async_trait]
impl ProtocolPort for AtOnce {
    fn id(&self) -> AdapterId {
        AdapterId::new("instant")
    }

    fn handles(&self, _: &Locator) -> Handles {
        Handles::Host
    }

    async fn probe(
        &self,
        _: &SourceRef,
        _: &RequestContext,
        _: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        Ok(Probe::default())
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let left = request.range.end - request.range.start;
        Ok(Box::new(Chunks { left }))
    }
}

#[async_trait]
impl ByteStream for Chunks {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        let size = self.left.min(CHUNK as u64);
        self.left -= size;
        Ok((size > 0).then(|| Bytes::from(vec![0; size as usize])))
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        None
    }

    fn answered_by(&self) -> Option<&Url> {
        None
    }
}

fn record(n: u64, queue: QueueId, download_limit: Option<u64>) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(n, 1),
        queue,
        name: format!("{n}.bin"),
        input: Locator::parse("https://example.com/file.bin").expect("fixture URL"),
        state: State::Active,
        directory: None,
        total_bytes: Some(LENGTH),
        completed_bytes: 0,
        created_at: Timestamp(1),
        completed_at: None,
        completion: None,
        ages_from: None,
        ageing_at: None,
        error_message: None,
        error_detail: None,
        error_challenge: None,
        context_revision: 0,
        disk_full: None,
        mime: None,
        has_ranges: Some(true),
        started_at: None,
        retry_at: None,
        elapsed_seconds: 0,
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        download_limit,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: "other".to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
        conflict: Default::default(),
    }
}

fn source(locator: &Locator) -> SourceRef {
    SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 1),
        locator: locator.clone(),
        state: None,
    }
}

fn whole() -> Ask {
    Ask {
        context: RequestContext::default(),
        options: RequestOptions::default(),
        range: 0..LENGTH,
        validator: None,
    }
}

/// Job A, running but reading nothing, whose limit changes each time
/// [`OtherJob::change`] is called while it is changing.
struct OtherJob<'a> {
    bandwidth: &'a Bandwidth,
    queue: QueueId,
    is_changing: bool,
    changes: Cell<u64>,
}

impl OtherJob<'_> {
    fn change(&self) {
        if !self.is_changing {
            return;
        }
        let changes = self.changes.get() + 1;
        self.changes.set(changes);
        let limit = 2_000 + 1_000 * (changes % 2);
        self.bandwidth.follow(&record(1, self.queue, Some(limit)));
    }
}

/// Passes all of `stream`, changing A after every chunk passed, while
/// what it paid for may be left; returns how long it took.
async fn read_all(stream: &mut dyn ByteStream, other: &OtherJob<'_>) -> Duration {
    let start = tokio::time::Instant::now();
    while stream.next_chunk().await.expect("chunk").is_some() {
        other.change();
    }
    start.elapsed()
}

/// Changes A while each of B's first pieces waits.
async fn while_waiting(clock: &CountingClock, other: &OtherJob<'_>) {
    let mut sleeps = clock.sleeps.subscribe();
    for _ in 0..CHANGES {
        let waited = tokio::time::timeout(PATIENCE, sleeps.changed()).await;
        waited
            .expect("a piece of B waited")
            .expect("the clock outlives the test");
        other.change();
    }
}

/// Job B downloads under its queue's limit while job A runs in `a_queue`.
/// How long B took, and how many times a piece of it waited.
async fn run(a_queue: QueueId, is_changing: bool) -> (Duration, u64) {
    let clock = Arc::new(CountingClock::default());
    let bandwidth = Arc::new(Bandwidth::new(clock.clone()));
    let b_queue = QueueId::from_parts(2, 2);
    bandwidth.set_queue(b_queue, Some(QUEUE_LIMIT));
    let a = record(1, a_queue, Some(2_000));
    let gateway = Gateway::new(Arc::new(AtOnce));
    let _a = Paced::new(&bandwidth, &a, gateway.clone());
    let b = Paced::new(&bandwidth, &record(2, b_queue, None), gateway);
    let caps = ConnectionCaps::new(&Settings::new(std::env::temp_dir()), clock.clone());
    let mut permit = caps
        .for_source(&source(&a.input))
        .try_acquire()
        .expect("a free cap");
    let mut response = b.open(&mut permit, whole()).await.expect("open");
    let other = OtherJob {
        bandwidth: &bandwidth,
        queue: a_queue,
        is_changing,
        changes: Cell::new(0),
    };
    let (took, ()) = tokio::join!(read_all(&mut *response, &other), while_waiting(&clock, &other));
    (took, b.pace().waits())
}

#[tokio::test(start_paused = true)]
async fn another_jobs_limit_change_leaves_a_jobs_credit_and_waits_alone() {
    for a_queue in [QueueId::from_parts(1, 1), QueueId::from_parts(2, 2)] {
        let unchanged = run(a_queue, false).await;
        let changed = run(a_queue, true).await;
        assert_eq!(changed, unchanged, "A in {a_queue:?}: B's time and waits");
    }
}
