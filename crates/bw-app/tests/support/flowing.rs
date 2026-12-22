//! A server with no speed of its own: bodies of any length, one per URL,
//! sent at once, so a limited download takes only the time its limit
//! sets. It counts the bytes its streams hand out, and can hold them back
//! past a count until released.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bytes::Bytes;
use tokio::sync::watch;

use super::served::body;
use super::within;
use url::Url;

const CHUNK: usize = 4 * 1024;

struct Body {
    bytes: Bytes,
    has_ranges: bool,
}

#[derive(Default)]
pub struct Flowing {
    bodies: HashMap<String, Body>,
    /// Bytes handed out by every stream so far.
    delivered: Arc<watch::Sender<u64>>,
    /// The count streams stop at; `None` lets them run.
    gate: Arc<watch::Sender<Option<u64>>>,
    /// How many times a stream asked for more and waited at the gate.
    stopped: Arc<watch::Sender<u64>>,
    opens: Mutex<Vec<(String, Range<u64>)>>,
    /// Whether probes wait for [`Self::release_probes`].
    are_probes_held: watch::Sender<bool>,
    /// Probes waiting to be released.
    probing: watch::Sender<u64>,
    /// The most each stream sends at a time, by the order streams open in,
    /// over again; [`CHUNK`] when empty.
    chunks: Vec<usize>,
    /// Streams opened so far.
    opened: watch::Sender<usize>,
    /// The failure the next read of any stream answers with, once the
    /// server has handed out the bytes it holds.
    failure: Arc<Mutex<Option<(u64, AdapterFailure)>>>,
}

impl Flowing {
    /// Serves `length` bytes at `url`, in ranges.
    pub fn serving(self, url: &str, length: u64) -> Self {
        self.with(url, length, true)
    }

    /// Serves `length` bytes at `url` in one stream, without ranges.
    pub fn serving_whole(self, url: &str, length: u64) -> Self {
        self.with(url, length, false)
    }

    fn with(mut self, url: &str, length: u64, has_ranges: bool) -> Self {
        let body = Body {
            bytes: body(length),
            has_ranges,
        };
        self.bodies.insert(url.to_owned(), body);
        self
    }

    /// The `n`th stream opened sends at most `chunks[n % len]` at a time.
    pub fn sending_chunks_of(mut self, chunks: &[usize]) -> Self {
        self.chunks = chunks.to_vec();
        self
    }

    /// Once `streams` streams were opened in all, within paused time's
    /// patience.
    pub async fn opened(&self, streams: usize) {
        let mut opened = self.opened.subscribe();
        let reached = within(opened.wait_for(|count| *count >= streams)).await;
        assert!(reached.is_some(), "{streams} streams were never opened");
    }

    /// The first read once `bytes` were handed out in all fails with
    /// `failure`.
    pub fn failing_after(self, bytes: u64, failure: AdapterFailure) -> Self {
        self.failure.lock().expect("failure").replace((bytes, failure));
        self
    }

    pub fn body(&self, url: &str) -> Bytes {
        self.bodies[url].bytes.clone()
    }

    /// Streams hand out no more than `bytes` in all until [`Self::release`].
    pub fn hold_after(&self, bytes: u64) {
        self.gate.send_replace(Some(bytes));
    }

    pub fn release(&self) {
        self.gate.send_replace(None);
    }

    pub fn hold_probes(&self) {
        self.are_probes_held.send_replace(true);
    }

    pub fn release_probes(&self) {
        self.are_probes_held.send_replace(false);
    }

    /// Once a probe waits to be released.
    pub async fn probe_held(&self) {
        let mut probing = self.probing.subscribe();
        let reached = within(probing.wait_for(|waiting| *waiting > 0)).await;
        assert!(reached.is_some(), "no probe was ever held");
    }

    pub fn stopped(&self) -> watch::Receiver<u64> {
        self.stopped.subscribe()
    }

    pub fn delivered(&self) -> watch::Receiver<u64> {
        self.delivered.subscribe()
    }

    /// The ranges opened at `url`, in order.
    pub fn opens(&self, url: &str) -> Vec<Range<u64>> {
        let opens = self.opens.lock().expect("opens");
        let at_url = opens.iter().filter(|(opened, _)| opened == url);
        at_url.map(|(_, range)| range.clone()).collect()
    }
}

#[async_trait]
impl ProtocolPort for Flowing {
    fn id(&self) -> AdapterId {
        AdapterId::new("flowing")
    }

    fn handles(&self, _: &Locator) -> Handles {
        Handles::Host
    }

    async fn probe(
        &self,
        source: &SourceRef,
        _: &RequestContext,
        _: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        if *self.are_probes_held.borrow() {
            self.probing.send_modify(|waiting| *waiting += 1);
            let mut held = self.are_probes_held.subscribe();
            held.wait_for(|is_held| !is_held)
                .await
                .expect("the server outlives its probes");
        }
        let body = &self.bodies[&source.locator.to_string()];
        Ok(Probe {
            size: Some(body.bytes.len() as u64),
            has_ranges: body.has_ranges,
            validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let url = request.source.locator.to_string();
        let bytes = &self.bodies[&url].bytes;
        let end = request.range.end.min(bytes.len() as u64);
        let range = request.range.start..end;
        let rest = bytes.slice(range.start as usize..range.end as usize);
        self.opens.lock().expect("opens").push((url, range));
        let index = *self.opened.borrow();
        self.opened.send_replace(index + 1);
        let chunk = self.chunks.get(index % self.chunks.len().max(1)).copied();
        Ok(Box::new(Stream {
            rest,
            chunk: chunk.unwrap_or(CHUNK),
            delivered: Arc::clone(&self.delivered),
            gate: self.gate.subscribe(),
            stopped: Arc::clone(&self.stopped),
            failure: Arc::clone(&self.failure),
        }))
    }
}

struct Stream {
    rest: Bytes,
    chunk: usize,
    delivered: Arc<watch::Sender<u64>>,
    gate: watch::Receiver<Option<u64>>,
    stopped: Arc<watch::Sender<u64>>,
    failure: Arc<Mutex<Option<(u64, AdapterFailure)>>>,
}

impl Stream {
    /// The failure due now, taken so it is answered once.
    fn failure(&self) -> Option<AdapterFailure> {
        let sent = *self.delivered.borrow();
        let mut failure = self.failure.lock().expect("failure");
        let is_due = failure.as_ref().is_some_and(|(after, _)| sent >= *after);
        if !is_due {
            return None;
        }
        failure.take().map(|(_, failure)| failure)
    }

    /// The most the gate lets out now, once it lets out anything.
    async fn allowed(&mut self) -> u64 {
        loop {
            let sent = *self.delivered.borrow();
            match *self.gate.borrow_and_update() {
                None => return u64::MAX,
                Some(limit) if limit > sent => return limit - sent,
                Some(_) => self.stopped.send_modify(|times| *times += 1),
            }
            self.gate
                .changed()
                .await
                .expect("the server outlives its streams");
        }
    }
}

#[async_trait]
impl ByteStream for Stream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        if self.rest.is_empty() {
            return Ok(None);
        }
        if let Some(failure) = self.failure() {
            return Err(ProtocolError::Failed(failure));
        }
        let allowed = usize::try_from(self.allowed().await).unwrap_or(usize::MAX);
        let chunk = self.rest.split_to(self.chunk.min(self.rest.len()).min(allowed));
        self.delivered
            .send_modify(|delivered| *delivered += chunk.len() as u64);
        Ok(Some(chunk))
    }
    fn content_digests(&self) -> Option<&ContentDigests> {
        None
    }

    fn answered_by(&self) -> Option<&Url> {
        None
    }
}
