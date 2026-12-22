//! A protocol over [`GatedProtocol`] whose streams fail at one offset, and
//! which counts its probes and logs every request and failure it answers.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bytes::Bytes;
use tokio::time::Instant;

use super::GatedProtocol;
use url::Url;

/// Streams that reach `offset` fail there with `failure`, `times` times.
pub struct Break {
    pub offset: u64,
    pub times: usize,
    pub failure: AdapterFailure,
}

/// A request the protocol received, on Tokio's clock.
#[derive(Clone, Debug)]
pub struct Request {
    pub at: Instant,
    pub url: String,
    pub is_probe: bool,
}

/// A break, for streams of one URL or of every URL.
struct Rule {
    url: Option<String>,
    rule: Break,
}

#[derive(Default)]
struct Log {
    rules: Mutex<Vec<Rule>>,
    probe_failures: Mutex<Vec<(String, AdapterFailure)>>,
    requests: Mutex<Vec<Request>>,
    failed_at: Mutex<Vec<Instant>>,
}

pub struct Breaking {
    inner: Arc<GatedProtocol>,
    log: Arc<Log>,
    probes: AtomicUsize,
}

impl Breaking {
    pub fn new(inner: Arc<GatedProtocol>, rule: Break) -> Self {
        let log = Log::default();
        log.rules.lock().expect("lock").push(Rule { url: None, rule });
        Self {
            inner,
            log: Arc::new(log),
            probes: AtomicUsize::new(0),
        }
    }

    /// How often the source was probed: once per attempt.
    pub fn probes(&self) -> usize {
        self.probes.load(Ordering::SeqCst)
    }

    /// Streams of `url` also fail at `rule`'s break.
    pub fn break_streams_of(&self, url: &str, rule: Break) {
        let url = Some(url.to_owned());
        self.log.rules.lock().expect("lock").push(Rule { url, rule });
    }

    /// The next probe of `url` fails with `failure`.
    pub fn fail_next_probe_of(&self, url: &str, failure: AdapterFailure) {
        let mut failures = self.log.probe_failures.lock().expect("lock");
        failures.push((url.to_owned(), failure));
    }

    /// Every probe and open so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.log.requests.lock().expect("lock").clone()
    }

    /// When each failure was answered, in order.
    pub fn failed_at(&self) -> Vec<Instant> {
        self.log.failed_at.lock().expect("lock").clone()
    }

    fn record(&self, url: String, is_probe: bool) {
        let request = Request {
            at: Instant::now(),
            url,
            is_probe,
        };
        self.log.requests.lock().expect("lock").push(request);
        self.inner.report();
    }

    fn probe_failure(&self, url: &str) -> Option<AdapterFailure> {
        let mut failures = self.log.probe_failures.lock().expect("lock");
        let index = failures.iter().position(|(failing, _)| failing == url)?;
        let (_, failure) = failures.remove(index);
        self.log.failed_at.lock().expect("lock").push(Instant::now());
        self.inner.report();
        Some(failure)
    }
}

struct BreakingStream {
    inner: Box<dyn ByteStream>,
    position: u64,
    url: String,
    log: Arc<Log>,
    protocol: Arc<GatedProtocol>,
}

impl BreakingStream {
    /// The failure to answer with, when this stream is at a break.
    fn breaking(&self) -> Option<AdapterFailure> {
        let mut rules = self.log.rules.lock().expect("lock");
        let applies = |rule: &Rule| rule.url.as_ref().is_none_or(|url| *url == self.url);
        let is_at_break = |rule: &Rule| rule.rule.offset == self.position && rule.rule.times > 0;
        let rule = rules.iter_mut().find(|rule| applies(rule) && is_at_break(rule))?;
        rule.rule.times -= 1;
        self.log.failed_at.lock().expect("lock").push(Instant::now());
        self.protocol.report();
        Some(rule.rule.failure.clone())
    }
}

#[async_trait]
impl ByteStream for BreakingStream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        if let Some(failure) = self.breaking() {
            return Err(failure.into());
        }
        let chunk = self.inner.next_chunk().await?;
        self.position += chunk.as_ref().map_or(0, |bytes| bytes.len() as u64);
        Ok(chunk)
    }
    fn content_digests(&self) -> Option<&ContentDigests> {
        self.inner.content_digests()
    }

    fn answered_by(&self) -> Option<&Url> {
        self.inner.answered_by()
    }
}

#[async_trait]
impl ProtocolPort for Breaking {
    fn id(&self) -> AdapterId {
        self.inner.id()
    }

    fn handles(&self, locator: &Locator) -> Handles {
        self.inner.handles(locator)
    }

    async fn probe(
        &self,
        source: &SourceRef,
        context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        let url = source.locator.to_string();
        self.record(url.clone(), true);
        if let Some(failure) = self.probe_failure(&url) {
            return Err(failure.into());
        }
        self.inner.probe(source, context, options).await
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let position = request.range.start;
        let url = request.source.locator.to_string();
        self.record(url.clone(), false);
        let inner = self.inner.open(request).await?;
        Ok(Box::new(BreakingStream {
            inner,
            position,
            url,
            log: Arc::clone(&self.log),
            protocol: Arc::clone(&self.inner),
        }))
    }
}
