//! An in-memory protocol whose streams can be held at a gate, slowed,
//! stalled, or failed.

use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, Probe, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bytes::Bytes;
use tokio::sync::watch;

use super::body;
use super::streams::{Streams, Tracked};

const CHUNK: usize = 4 * 1024;

/// Serves [`body`] in 4 KiB chunks. A stream that starts at or before
/// `gate_at` waits there until
/// [`GatedProtocol::release`]; queued failures answer the next opens.
pub struct GatedProtocol {
    gate_at: u64,
    /// Every stream waits at its first byte until the release.
    is_holding_starts: bool,
    /// Streams of this URL fail once past the gate.
    failing_url: Option<String>,
    streams: Arc<Mutex<Streams>>,
    has_ranges: bool,
    /// The probe reports the body's size.
    has_size: bool,
    chunk_delay: Duration,
    /// The first stream to start here never delivers a byte.
    stall_first_at: Option<u64>,
    /// The first stream to start at this offset waits this long per chunk.
    slow_first_at: Option<(u64, Duration)>,
    /// Opens after the first `.0` take `.1` to answer.
    late_opens: Option<(usize, Duration)>,
    validator: Mutex<Validator>,
    /// The name the probe suggests per URL; `file.bin` for the rest.
    suggestions: Mutex<HashMap<String, String>>,
    gate: watch::Sender<bool>,
    opens: Mutex<Vec<Range<u64>>>,
    /// The options of every probe and open, in order.
    requests: watch::Sender<Vec<RequestOptions>>,
    failures: Mutex<VecDeque<AdapterFailure>>,
}

impl GatedProtocol {
    pub fn gated_at(gate_at: u64) -> Self {
        Self {
            gate_at,
            is_holding_starts: false,
            failing_url: None,
            streams: Arc::default(),
            has_ranges: true,
            has_size: true,
            chunk_delay: Duration::ZERO,
            stall_first_at: None,
            slow_first_at: None,
            late_opens: None,
            validator: Mutex::new(Validator::StrongEtag("\"v1\"".to_owned())),
            suggestions: Mutex::default(),
            gate: watch::Sender::new(false),
            opens: Mutex::new(Vec::new()),
            requests: watch::Sender::new(Vec::new()),
            failures: Mutex::new(VecDeque::new()),
        }
    }

    pub fn open() -> Self {
        let protocol = Self::gated_at(0);
        protocol.release();
        protocol
    }

    /// Holds every stream before its first byte until the release.
    pub fn held() -> Self {
        Self {
            is_holding_starts: true,
            ..Self::gated_at(0)
        }
    }

    /// Streams of `url` fail once the gate opens.
    pub fn failing_streams_of(self, url: &str) -> Self {
        Self {
            failing_url: Some(url.to_owned()),
            ..self
        }
    }

    /// Reports that the source ignores range requests.
    pub fn without_ranges(self) -> Self {
        Self {
            has_ranges: false,
            ..self
        }
    }

    /// Reports no size, as a server that sends no length.
    pub fn without_size(self) -> Self {
        Self {
            has_size: false,
            ..self
        }
    }

    /// The first stream that starts at `offset` waits `delay` before each chunk.
    pub fn slowing_first_at(self, offset: u64, delay: Duration) -> Self {
        Self {
            slow_first_at: Some((offset, delay)),
            ..self
        }
    }

    /// Every open after the first `count` takes `delay` to answer.
    pub fn answering_late_after(self, count: usize, delay: Duration) -> Self {
        Self {
            late_opens: Some((count, delay)),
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

    /// Probes of `url` suggest `name`.
    pub fn suggest(&self, url: &str, name: &str) {
        let mut suggestions = self.suggestions.lock().expect("lock");
        suggestions.insert(url.to_owned(), name.to_owned());
    }

    /// Closes the gate again for streams that start later.
    pub fn hold(&self) {
        self.gate.send_replace(false);
    }

    pub fn release(&self) {
        self.gate.send_replace(true);
    }

    /// The source's file changed: later probes answer with `validator`.
    pub fn changed_to(&self, validator: Validator) {
        *self.validator.lock().expect("lock") = validator;
    }

    pub fn fail_next_open(&self, failure: AdapterFailure) {
        self.failures.lock().expect("lock").push_back(failure);
    }

    /// Streams waiting at the gate now.
    pub fn at_gate(&self) -> usize {
        self.streams.lock().expect("lock").waiting
    }

    pub fn opens(&self) -> Vec<Range<u64>> {
        self.opens.lock().expect("lock").clone()
    }

    /// Waits until `count` probes and opens were made, and returns the
    /// options of each, in order.
    pub async fn requested(&self, count: usize) -> Vec<RequestOptions> {
        let mut requests = self.requests.subscribe();
        let seen = requests
            .wait_for(|requests| requests.len() >= count)
            .await
            .expect("protocol lives");
        seen.clone()
    }

    /// Streams of `url` open now.
    pub fn live(&self, url: &str) -> usize {
        let streams = self.streams.lock().expect("lock");
        streams.live.get(url).copied().unwrap_or(0)
    }

    /// The most streams that were ever open at once, over every URL.
    pub fn peak(&self) -> usize {
        self.streams.lock().expect("lock").peak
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
    is_holding_start: bool,
    is_failing: bool,
    gate: watch::Receiver<bool>,
    tracked: Tracked,
}

impl GatedStream {
    fn is_at_gate(&self) -> bool {
        let is_at_start = self.is_holding_start && self.position == self.started_at;
        let is_at_offset = self.started_at <= self.gate_at && self.position >= self.gate_at;
        is_at_start || is_at_offset
    }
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
        if self.is_at_gate() {
            self.tracked.reach_gate();
            self.gate
                .wait_for(|is_open| *is_open)
                .await
                .expect("gate sender lives");
            self.tracked.pass_gate();
        }
        if self.is_failing {
            let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "reset");
            return Err(failure.into());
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

    async fn probe(
        &self,
        source: &SourceRef,
        _context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        self.requests.send_modify(|requests| requests.push(options));
        let suggested = {
            let suggestions = self.suggestions.lock().expect("lock");
            suggestions.get(&source.locator.to_string()).cloned()
        };
        Ok(Probe {
            size: self.has_size.then(|| body().len() as u64),
            has_ranges: self.has_ranges,
            validator: Some(self.validator.lock().expect("lock").clone()),
            suggested_name: Some(suggested.unwrap_or_else(|| "file.bin".to_owned())),
            mime: "application/octet-stream".parse().ok(),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        self.requests
            .send_modify(|requests| requests.push(request.options));
        let (is_first, earlier) = {
            let mut opens = self.opens.lock().expect("lock");
            let is_first = opens.iter().all(|open| open.start != request.range.start);
            opens.push(request.range.clone());
            (is_first, opens.len() - 1)
        };
        let start = request.range.start;
        let is_stalled = is_first && self.stall_first_at == Some(start);
        let delay = match self.slow_first_at {
            Some((offset, delay)) if is_first && offset == start => delay,
            _ => self.chunk_delay,
        };
        if let Some((_, late)) = self.late_opens.filter(|(count, _)| earlier >= *count) {
            tokio::time::sleep(late).await;
        }
        if let Some(failure) = self.failures.lock().expect("lock").pop_front() {
            return Err(failure.into());
        }
        let url = request.source.locator.to_string();
        self.streams.lock().expect("lock").opened(&url);
        let tracked = Tracked {
            streams: Arc::clone(&self.streams),
            url: url.clone(),
        };
        let len = body().len() as u64;
        Ok(Box::new(GatedStream {
            body: body(),
            position: request.range.start,
            end: request.range.end.min(len),
            gate_at: self.gate_at,
            started_at: request.range.start,
            delay,
            is_stalled,
            is_holding_start: self.is_holding_starts,
            is_failing: self.failing_url.as_ref() == Some(&url),
            gate: self.gate.subscribe(),
            tracked,
        }))
    }
}
