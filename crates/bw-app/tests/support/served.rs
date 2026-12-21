//! A server that serves one body with chosen digests, and the helpers
//! verification tests build their bodies and checksums with.

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{
    AdapterFailure, ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort, Retry, VerifyPort,
};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bw_testkit::fakes::{FNV1A_64, FnvVerifier};
use bytes::Bytes;
use tokio::sync::watch;

pub use super::counting::Counting;
pub use super::served_stream::Dropping;
use super::served_stream::Stream;
pub use super::verifying::{Events, Fixture, Setup, stopped_at, storage};

/// What these tests measure sizes in: one segment-map block, the smallest
/// segment, and a quarter of what verification hashes at a time.
pub const UNIT: u64 = 64 * 1024;
/// What verification reads and hashes at a time in these tests.
pub const HASH_CHUNK: u64 = 4 * UNIT;
/// Served as the first byte of the first corrupted download; each later
/// one is one less, so no two corrupted downloads hash alike.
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

/// Serves one body with the digests its probe reports; can corrupt the
/// first downloads, hold streams at an offset until released, and expire.
pub struct Served {
    pub body: Bytes,
    /// What the first probe reports.
    pub digests: Vec<Checksum>,
    /// What later probes report; `None` repeats `digests`.
    pub later_digests: Option<Vec<Checksum>>,
    pub is_size_known: bool,
    /// Probes after this many fail with `link_expired`.
    pub expires_after: usize,
    pub probes: AtomicUsize,
    pub suggested_name: Option<String>,
    /// Downloads, counted by opens at offset 0, that get a flipped first byte.
    pub corrupt_downloads: usize,
    pub downloads: AtomicUsize,
    pub gate_at: u64,
    /// Downloads before this one, counted from 0, are not held.
    pub gate_downloads_from: usize,
    /// Streams that start at or past `gate_at` are not held.
    pub is_gating_earlier_starts: bool,
    pub gate: watch::Sender<bool>,
    /// Streams that start before this fail with a transient network error
    /// once they reach it.
    pub fail_at: u64,
    /// Set once a stream waits at `gate_at`.
    pub reached: Arc<watch::Sender<bool>>,
    /// Each stream gives the digest of its correct bytes in this algorithm,
    /// as `Content-Digest` does.
    pub content_digest: Option<Algorithm>,
    /// Streams give the whole-file digest the probe reports as their
    /// content digest, as a server that mislabels it does.
    pub is_digesting_as_whole_file: bool,
    /// Streams that start before this give no content digest.
    pub undigested_before: u64,
    /// Content digests cover the whole body, whatever range is asked for,
    /// as a `200` to a range request gives them.
    pub is_digesting_whole_body: bool,
    /// Streams starting at one of these offsets give a wrong content
    /// digest, once per entry.
    pub wrong_content_at: Mutex<Vec<u64>>,
    /// Streams starting at one of these offsets send a bad first byte,
    /// once per entry, and another each time, under a right digest.
    pub bad_bytes_at: Mutex<Vec<u64>>,
    /// Where each stream started, in order.
    pub opened_at: Mutex<Vec<u64>>,
    /// Drops the stream every so many bytes served.
    pub dropping: Arc<Dropping>,
    /// A request for a range starting here gets no response until the
    /// gate opens.
    pub held_open_at: u64,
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
            opened_at: Mutex::new(Vec::new()),
            dropping: Arc::new(Dropping::new(u64::MAX)),
            held_open_at: u64::MAX,
        }
    }

    /// Where each stream started, in order.
    pub fn opens(&self) -> Vec<u64> {
        self.opened_at.lock().expect("opens").clone()
    }

    /// The content digests a stream of `range` gives.
    async fn content_digests(&self, range: Range<u64>) -> Option<ContentDigests> {
        let algorithm = self.content_digest.clone()?;
        if range.start < self.undigested_before {
            return None;
        }
        if self.is_digesting_as_whole_file {
            let whole = self.digests.first()?;
            return Some(ContentDigests {
                covers: range,
                digests: vec![(whole.algorithm.clone(), whole.expected.clone())],
            });
        }
        let range = if self.is_digesting_whole_body {
            0..self.body.len() as u64
        } else {
            range
        };
        let is_wrong = {
            let mut wrong = self.wrong_content_at.lock().expect("wrong digests");
            let at = wrong.iter().position(|at| *at == range.start);
            at.map(|at| wrong.remove(at))
        };
        let mut hasher = FnvVerifier::default().hasher(&algorithm).await.expect("fnv");
        hasher.update(&self.body[range.start as usize..range.end as usize]);
        hasher.update(if is_wrong.is_some() { b"wrong" } else { b"" });
        // A body of unknown length is digested to its end, as a `200`
        // without `Content-Length` covers it.
        let end = if self.is_size_known {
            range.end
        } else {
            RangeRequest::OPEN_END
        };
        Some(ContentDigests {
            covers: range.start..end,
            digests: vec![(algorithm, hasher.finish())],
        })
    }

    /// Waits for the gate before answering a request from `held_open_at`.
    async fn hold_open(&self, start: u64) {
        if start == self.held_open_at {
            self.reached.send_replace(true);
            let mut gate = self.gate.subscribe();
            drop(gate.wait_for(|is_open| *is_open).await);
        }
    }

    /// Spoils the first of `bytes`, a stream from `at`, if one is due.
    fn spoil(&self, at: u64, bytes: &mut [u8]) {
        let mut bad = self.bad_bytes_at.lock().expect("bad bytes");
        let Some(index) = bad.iter().position(|start| *start == at) else {
            return;
        };
        bad.remove(index);
        let left = bad.iter().filter(|start| **start == at).count();
        if let Some(first) = bytes.first_mut() {
            *first = FLIPPED - left as u8;
        }
    }

    pub fn downloads(&self) -> usize {
        self.downloads.load(Ordering::SeqCst)
    }

    pub fn probes(&self) -> usize {
        self.probes.load(Ordering::SeqCst)
    }

    /// The digests probe number `probe`, from 0, reports.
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
            has_ranges: self.is_size_known,
            validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
            digests: self.digests_for(probe),
            suggested_name: self.suggested_name.clone(),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let range = request.range.start..request.range.end.min(self.body.len() as u64);
        self.hold_open(range.start).await;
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
            fail_at: if range.start < self.fail_at {
                self.fail_at
            } else {
                u64::MAX
            },
            digests,
            dropping: Arc::clone(&self.dropping),
        };
        Ok(Box::new(stream))
    }
}
