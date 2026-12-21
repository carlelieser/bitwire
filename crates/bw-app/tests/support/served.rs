//! An engine whose only server serves one body with chosen digests, and
//! whose events a test can wait on, so assertions follow events.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ids::{AdapterId, JobId};
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{
    ByteStream, DomainEvent, EventSink, Hasher, JobRecord, Probe, ProtocolError, ProtocolPort,
    SignatureCheck, Signer, VerifyError, VerifyPort,
};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bw_testkit::fakes::{FNV1A_64, FakeNetEnv, FnvVerifier, MemoryState, MemoryStorage, PausedClock};
use bytes::Bytes;
use tokio::sync::watch;

pub use super::counting::Counting;

use super::{URL, folder};

pub const MIB: u64 = 1024 * 1024;
/// Served after the first byte of a corrupted download.
pub const FLIPPED: u8 = 0xff;

pub fn body(len: u64) -> Bytes {
    (0..len)
        .map(|index| (index % 251) as u8)
        .collect::<Vec<u8>>()
        .into()
}

pub async fn fnv(bytes: &[u8]) -> Digest {
    let mut hasher = FnvVerifier::default().hasher(&FNV1A_64).await.expect("fnv");
    hasher.update(bytes);
    hasher.finish()
}

pub fn checksum(algorithm: Algorithm, expected: Digest) -> Checksum {
    Checksum {
        algorithm,
        expected,
        scope: ChecksumScope::WholeFile,
        origin: ChecksumOrigin::Header,
        actual: None,
        verified_at: None,
    }
}

/// Serves one body with the digests its probe reports; can corrupt the
/// first downloads and hold streams at an offset until released.
pub struct Served {
    pub body: Bytes,
    pub digests: Vec<Checksum>,
    pub suggested_name: Option<String>,
    /// Downloads, counted by opens at offset 0, that get a flipped first byte.
    pub corrupt_downloads: usize,
    pub downloads: AtomicUsize,
    pub gate_at: u64,
    pub gate: watch::Sender<bool>,
    /// Set once a stream waits at `gate_at`.
    pub reached: Arc<watch::Sender<bool>>,
}

impl Served {
    pub fn new(body: Bytes, digests: Vec<Checksum>) -> Self {
        Self {
            gate_at: u64::MAX,
            body,
            digests,
            suggested_name: None,
            corrupt_downloads: 0,
            downloads: AtomicUsize::new(0),
            gate: watch::Sender::new(false),
            reached: Arc::new(watch::Sender::new(false)),
        }
    }

    pub fn downloads(&self) -> usize {
        self.downloads.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ProtocolPort for Served {
    fn id(&self) -> AdapterId {
        AdapterId::new("served")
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
        Ok(Probe {
            size: Some(self.body.len() as u64),
            has_ranges: true,
            validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
            digests: self.digests.clone(),
            suggested_name: self.suggested_name.clone(),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let range = request.range.start..request.range.end.min(self.body.len() as u64);
        let mut bytes = self.body.slice(range.start as usize..range.end as usize).to_vec();
        if range.start == 0 {
            let download = self.downloads.fetch_add(1, Ordering::SeqCst);
            if download < self.corrupt_downloads {
                bytes[0] = FLIPPED;
            }
        }
        let stream = Stream {
            at: range.start,
            bytes: bytes.into(),
            gate_at: self.gate_at,
            gate: self.gate.subscribe(),
            reached: Arc::clone(&self.reached),
        };
        Ok(Box::new(stream))
    }
}

struct Stream {
    at: u64,
    bytes: Bytes,
    gate_at: u64,
    gate: watch::Receiver<bool>,
    reached: Arc<watch::Sender<bool>>,
}

#[async_trait]
impl ByteStream for Stream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        if self.bytes.is_empty() {
            return Ok(None);
        }
        if self.at >= self.gate_at {
            self.reached.send_replace(true);
            // A closed sender leaves the stream held, as an engine stop expects.
            if self.gate.wait_for(|is_open| *is_open).await.is_err() {
                std::future::pending::<()>().await;
            }
        }
        let until_gate = self.gate_at.saturating_sub(self.at).max(1);
        let length = (64 * 1024).min(self.bytes.len()).min(until_gate as usize);
        self.at += length as u64;
        Ok(Some(self.bytes.split_to(length)))
    }
}

/// Keeps every event and wakes waiters on each.
#[derive(Default)]
pub struct Events {
    pub seen: std::sync::Mutex<Vec<DomainEvent>>,
    pub count: watch::Sender<usize>,
}

impl EventSink for Events {
    fn publish(&self, event: DomainEvent) {
        self.seen.lock().expect("events").push(event);
        self.count.send_modify(|count| *count += 1);
    }
}

pub struct Setup {
    pub state: Arc<MemoryState>,
    pub storage: Arc<MemoryStorage>,
    pub protocol: Arc<Served>,
    pub connections: usize,
}

impl Setup {
    /// A fresh engine's ports, with one connection per job.
    pub fn new(protocol: Arc<Served>) -> Self {
        Self {
            state: Arc::default(),
            storage: storage(),
            protocol,
            connections: 1,
        }
    }
}

pub struct Fixture {
    pub engine: Engine,
    pub events: Arc<Events>,
    pub storage: Arc<MemoryStorage>,
}

impl Fixture {
    pub async fn start(setup: Setup) -> Self {
        Self::start_verifying(setup, Arc::new(Counting::default())).await
    }

    pub async fn start_verifying(setup: Setup, verifier: Arc<Counting>) -> Self {
        let Setup {
            state,
            storage,
            protocol,
            connections,
        } = setup;
        let events = Arc::new(Events::default());
        let ports = Ports {
            state,
            storage: storage.clone(),
            protocols: vec![protocol],
            clock: Arc::new(PausedClock::default()),
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![verifier],
        };
        let settings = Settings {
            connections_per_job: connections,
            ..super::settings()
        };
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Self {
            engine,
            events,
            storage,
        }
    }

    pub async fn add(&self) -> JobId {
        let add = AddJob {
            input: Locator::parse(URL).expect("fixture URL"),
            directory: None,
            queue: None,
        };
        self.engine.add(add).await.expect("add").id
    }

    /// The job once `condition` holds, checked again after every event.
    pub async fn until(&self, id: JobId, condition: impl Fn(&JobRecord) -> bool) -> JobRecord {
        let mut count = self.events.count.subscribe();
        loop {
            let job = self.engine.job(id).await.expect("job exists");
            if condition(&job) {
                return job;
            }
            count.changed().await.expect("the engine publishes");
        }
    }

    pub async fn settled(&self, id: JobId) -> JobRecord {
        self.until(id, |job| job.state.is_terminal()).await
    }

    pub fn target(&self) -> std::path::PathBuf {
        folder().join("file.bin")
    }
}

pub fn storage() -> Arc<MemoryStorage> {
    Arc::new(MemoryStorage::default().with_folder(folder()))
}
