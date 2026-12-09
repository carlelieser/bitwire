//! A gated in-memory protocol, a real-time clock, and an engine wired to fakes.
#![allow(dead_code, reason = "each test binary uses part of the shared support")]

use std::collections::VecDeque;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bw_app::{Engine, Ports, Settings};
use bw_core::ids::{AdapterId, JobId};
use bw_core::job::State;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ClockPort, JobRecord, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, SourceRef};
use bw_core::time::Timestamp;
use bw_core::validator::Validator;
use bw_testkit::fakes::{MemoryState, MemoryStorage, RecordingSink};
use bytes::Bytes;
use tokio::sync::watch;

pub const URL: &str = "https://example.com/files/file.bin";
/// One segment-map block.
pub const BLOCK: u64 = 64 * 1024;
const CHUNK: usize = 4 * 1024;

/// Four blocks of bytes that differ from block to block.
pub fn body() -> Bytes {
    (0..4 * BLOCK)
        .map(|index| (index % 251) as u8)
        .collect::<Vec<u8>>()
        .into()
}

/// Wall and monotonic time from the system, with Tokio sleeps.
pub struct RealClock;

#[async_trait]
impl ClockPort for RealClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wall(&self) -> Timestamp {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("after 1970")
            .as_secs();
        Timestamp(i64::try_from(seconds).expect("fits"))
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}

/// Serves [`body`] in 4 KiB chunks. A stream that starts at or before
/// `gate_at` waits there until
/// [`GatedProtocol::release`]; queued failures answer the next opens.
pub struct GatedProtocol {
    gate_at: u64,
    has_ranges: bool,
    chunk_delay: Duration,
    /// The first stream to start here never delivers a byte.
    stall_first_at: Option<u64>,
    gate: watch::Sender<bool>,
    opens: Mutex<Vec<Range<u64>>>,
    failures: Mutex<VecDeque<AdapterFailure>>,
}

impl GatedProtocol {
    pub fn gated_at(gate_at: u64) -> Self {
        Self {
            gate_at,
            has_ranges: true,
            chunk_delay: Duration::ZERO,
            stall_first_at: None,
            gate: watch::Sender::new(false),
            opens: Mutex::new(Vec::new()),
            failures: Mutex::new(VecDeque::new()),
        }
    }

    pub fn open() -> Self {
        let protocol = Self::gated_at(0);
        protocol.release();
        protocol
    }

    /// Reports that the source ignores range requests.
    pub fn without_ranges(self) -> Self {
        Self {
            has_ranges: false,
            ..self
        }
    }

    /// Waits `delay` before every chunk.
    pub fn with_chunk_delay(self, delay: Duration) -> Self {
        Self {
            chunk_delay: delay,
            ..self
        }
    }

    /// The first stream that starts at `offset` stalls forever.
    pub fn stalling_first_at(self, offset: u64) -> Self {
        Self {
            stall_first_at: Some(offset),
            ..self
        }
    }

    pub fn release(&self) {
        self.gate.send_replace(true);
    }

    pub fn fail_next_open(&self, failure: AdapterFailure) {
        self.failures.lock().expect("lock").push_back(failure);
    }

    pub fn opens(&self) -> Vec<Range<u64>> {
        self.opens.lock().expect("lock").clone()
    }
}

struct GatedStream {
    body: Bytes,
    position: u64,
    end: u64,
    gate_at: u64,
    started_at: u64,
    delay: Duration,
    is_stalled: bool,
    gate: watch::Receiver<bool>,
}

#[async_trait]
impl ByteStream for GatedStream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        if self.position >= self.end {
            return Ok(None);
        }
        if self.is_stalled {
            std::future::pending::<()>().await;
        }
        tokio::time::sleep(self.delay).await;
        if self.started_at <= self.gate_at && self.position >= self.gate_at {
            self.gate
                .wait_for(|is_open| *is_open)
                .await
                .expect("gate sender lives");
        }
        let start = usize::try_from(self.position).expect("small");
        let end = (start + CHUNK).min(usize::try_from(self.end).expect("small"));
        self.position = end as u64;
        Ok(Some(self.body.slice(start..end)))
    }
}

#[async_trait]
impl ProtocolPort for GatedProtocol {
    fn id(&self) -> AdapterId {
        AdapterId::new("gated")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        match locator {
            Locator::Url(_) => Handles::Scheme,
            _ => Handles::No,
        }
    }

    async fn probe(&self, _source: &SourceRef, _context: &RequestContext) -> Result<Probe, ProtocolError> {
        Ok(Probe {
            size: Some(body().len() as u64),
            has_ranges: self.has_ranges,
            validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
            suggested_name: Some("file.bin".to_owned()),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let is_stalled = {
            let mut opens = self.opens.lock().expect("lock");
            let is_first = opens.iter().all(|open| open.start != request.range.start);
            opens.push(request.range.clone());
            is_first && self.stall_first_at == Some(request.range.start)
        };
        if let Some(failure) = self.failures.lock().expect("lock").pop_front() {
            return Err(failure.into());
        }
        let len = body().len() as u64;
        Ok(Box::new(GatedStream {
            body: body(),
            position: request.range.start,
            end: request.range.end.min(len),
            gate_at: self.gate_at,
            started_at: request.range.start,
            delay: self.chunk_delay,
            is_stalled,
            gate: self.gate.subscribe(),
        }))
    }
}

pub struct Fixture {
    pub engine: Engine,
    pub storage: Arc<MemoryStorage>,
    pub events: Arc<RecordingSink>,
    pub protocol: Arc<GatedProtocol>,
}

pub fn folder() -> PathBuf {
    std::env::temp_dir().join("bitwire-app-tests")
}

pub fn settings() -> Settings {
    Settings {
        retry_base: Duration::from_millis(1),
        checkpoint_interval: Duration::ZERO,
        ..Settings::new(folder())
    }
}

/// What an engine starts on, besides its protocol.
pub struct Setup {
    pub state: Arc<MemoryState>,
    pub storage: Arc<MemoryStorage>,
    pub settings: Settings,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            state: Arc::default(),
            storage: Arc::default(),
            settings: settings(),
        }
    }
}

impl Fixture {
    pub async fn start(protocol: GatedProtocol) -> Self {
        Self::start_on(Arc::new(MemoryState::default()), protocol).await
    }

    pub async fn start_on(state: Arc<MemoryState>, protocol: GatedProtocol) -> Self {
        Self::start_with(
            Setup {
                state,
                ..Setup::default()
            },
            protocol,
        )
        .await
    }

    pub async fn start_with(setup: Setup, protocol: GatedProtocol) -> Self {
        let Setup {
            state,
            storage,
            settings,
        } = setup;
        let events = Arc::new(RecordingSink::default());
        let protocol = Arc::new(protocol);
        let ports = Ports {
            state,
            storage: storage.clone(),
            protocols: vec![protocol.clone()],
            clock: Arc::new(RealClock),
            events: events.clone(),
        };
        let engine = Engine::start(ports, settings).await.expect("engine starts");
        Self {
            engine,
            storage,
            events,
            protocol,
        }
    }

    /// Polls until the job satisfies `condition`, for at most five seconds.
    pub async fn wait_for(&self, id: JobId, condition: impl Fn(&JobRecord) -> bool) -> JobRecord {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let job = self.engine.job(id).await.expect("job exists");
            if condition(&job) {
                return job;
            }
            assert!(
                Instant::now() < deadline,
                "job never got there; last seen {job:?}"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    pub async fn wait_for_state(&self, id: JobId, state: State) -> JobRecord {
        self.wait_for(id, |job| job.state == state).await
    }
}
