use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, Probe, ProtocolError, ProtocolPort, Retry, VerifyPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bw_testkit::fakes::{FNV1A_64, FnvVerifier};
use bytes::Bytes;
use tokio::sync::watch;

pub use super::counting::Counting;
pub use super::served_ends::{EndGates, both_orders};
pub use super::served_faults::BUSY_FOR;
pub use super::served_stream::Dropping;
use super::served_stream::Stream;
pub use super::verifying::{Fixture, Setup, stopped_at, storage};

pub const UNIT: u64 = 64 * 1024;
pub const HASH_CHUNK: u64 = 4 * UNIT;
/// Each later corrupted download's first byte is one less, so no two hash alike.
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
        resource: None,
        origin: ChecksumOrigin::Header,
        actual: None,
        verified_at: None,
    }
}

pub struct Served {
    pub body: Bytes,
    pub digests: Vec<Checksum>,
    pub later_digests: Option<Vec<Checksum>>,
    pub is_size_known: bool,
    pub has_ranges_without_size: bool,
    pub expires_after: usize,
    pub probes: AtomicUsize,
    pub suggested_name: Option<String>,
    pub corrupt_downloads: usize,
    pub downloads: AtomicUsize,
    pub gate_at: u64,
    pub gate_downloads_from: usize,
    pub is_gating_earlier_starts: bool,
    pub gate: watch::Sender<bool>,
    pub fail_at: u64,
    pub reached: Arc<watch::Sender<bool>>,
    pub content_digest: Option<Algorithm>,
    pub is_digesting_as_whole_file: bool,
    pub undigested_before: u64,
    pub is_digesting_whole_body: bool,
    pub wrong_content_at: Mutex<Vec<u64>>,
    pub bad_bytes_at: Mutex<Vec<u64>>,
    pub bad_byte_at: Mutex<Vec<u64>>,
    pub opened_at: Mutex<Vec<u64>>,
    pub dropping: Arc<Dropping>,
    pub held_open_at: u64,
    pub open_gate: Option<watch::Sender<bool>>,
    pub truncated_at: Mutex<Vec<u64>>,
    pub busy_at: Mutex<Vec<u64>>,
    pub busy_for: std::time::Duration,
    pub requested: Mutex<Vec<(tokio::time::Instant, u64)>>,
    pub end_gates: EndGates,
}

impl Served {
    pub fn new(body: Bytes, digests: Vec<Checksum>) -> Self {
        Self {
            gate_at: u64::MAX,
            gate_downloads_from: 0,
            is_gating_earlier_starts: false,
            fail_at: u64::MAX,
            undigested_before: 0,
            is_digesting_as_whole_file: false,
            is_digesting_whole_body: false,
            body,
            digests,
            later_digests: None,
            is_size_known: true,
            has_ranges_without_size: false,
            expires_after: usize::MAX,
            probes: AtomicUsize::new(0),
            suggested_name: None,
            corrupt_downloads: 0,
            downloads: AtomicUsize::new(0),
            gate: watch::Sender::new(false),
            reached: Arc::new(watch::Sender::new(false)),
            content_digest: None,
            wrong_content_at: Mutex::new(Vec::new()),
            bad_bytes_at: Mutex::new(Vec::new()),
            bad_byte_at: Mutex::new(Vec::new()),
            opened_at: Mutex::new(Vec::new()),
            dropping: Arc::new(Dropping::new(u64::MAX)),
            held_open_at: u64::MAX,
            open_gate: None,
            truncated_at: Mutex::new(Vec::new()),
            busy_at: Mutex::new(Vec::new()),
            busy_for: BUSY_FOR,
            requested: Mutex::new(Vec::new()),
            end_gates: EndGates::default(),
        }
    }

    pub fn opens(&self) -> Vec<u64> {
        self.opened_at.lock().expect("opens").clone()
    }

    pub fn downloads(&self) -> usize {
        self.downloads.load(Ordering::SeqCst)
    }

    pub fn probes(&self) -> usize {
        self.probes.load(Ordering::SeqCst)
    }

    fn digests_for(&self, probe: usize) -> Vec<Checksum> {
        match (&self.later_digests, probe) {
            (Some(later), 1..) => later.clone(),
            _ => self.digests.clone(),
        }
    }
}

fn expired() -> ProtocolError {
    let failure = AdapterFailure::new(JobErrorKind::LinkExpired, Retry::Fatal, "the link expired");
    ProtocolError::Failed(failure)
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
        let probe = self.probes.fetch_add(1, Ordering::SeqCst);
        if probe >= self.expires_after {
            return Err(expired());
        }
        Ok(Probe {
            size: self.is_size_known.then_some(self.body.len() as u64),
            has_ranges: self.is_size_known || self.has_ranges_without_size,
            validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
            digests: self.digests_for(probe),
            suggested_name: self.suggested_name.clone(),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let range = request.range.start..request.range.end.min(self.body.len() as u64);
        self.hold_open(range.start).await;
        self.answer_busy(range.start)?;
        self.opened_at.lock().expect("opens").push(range.start);
        let digests = self.content_digests(range.clone()).await;
        let mut bytes = self.body.slice(range.start as usize..range.end as usize).to_vec();
        let download = if range.start == 0 {
            self.downloads.fetch_add(1, Ordering::SeqCst)
        } else {
            self.downloads().saturating_sub(1)
        };
        let first = bytes.first_mut().filter(|_| download < self.corrupt_downloads);
        if let Some(first) = first.filter(|_| range.start == 0) {
            *first = FLIPPED - download as u8;
        }
        self.spoil(range.start, &mut bytes);
        self.spoil_within(&range, &mut bytes);
        self.truncate(&range, &mut bytes);
        let is_gated = download >= self.gate_downloads_from;
        let is_later_start = self.is_gating_earlier_starts && range.start >= self.gate_at;
        let gate_at = if is_gated && !is_later_start {
            self.gate_at
        } else {
            u64::MAX
        };
        let stream = Stream {
            at: range.start,
            bytes: bytes.into(),
            gate_at,
            gate: self.gate.subscribe(),
            reached: Arc::clone(&self.reached),
            fail_at: self.fails_at(range.start),
            digests,
            dropping: Arc::clone(&self.dropping),
            end_gate: self.end_gates.gate(range.start),
        };
        Ok(Box::new(stream))
    }
}
