//! A protocol over [`GatedProtocol`] whose streams fail at one offset, and
//! which counts its probes.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, SourceRef};
use bytes::Bytes;

use super::GatedProtocol;

/// Streams that reach `offset` fail there with `failure`, `times` times.
pub struct Break {
    pub offset: u64,
    pub times: usize,
    pub failure: AdapterFailure,
}

pub struct Breaking {
    inner: Arc<GatedProtocol>,
    rule: Arc<Mutex<Break>>,
    probes: AtomicUsize,
}

impl Breaking {
    pub fn new(inner: Arc<GatedProtocol>, rule: Break) -> Self {
        Self {
            inner,
            rule: Arc::new(Mutex::new(rule)),
            probes: AtomicUsize::new(0),
        }
    }

    /// How often the source was probed: once per attempt.
    pub fn probes(&self) -> usize {
        self.probes.load(Ordering::SeqCst)
    }
}

struct BreakingStream {
    inner: Box<dyn ByteStream>,
    position: u64,
    rule: Arc<Mutex<Break>>,
}

impl BreakingStream {
    /// The failure to answer with, when this stream is at the break.
    fn breaking(&self) -> Option<AdapterFailure> {
        let mut rule = self.rule.lock().expect("lock");
        let is_at_break = rule.offset == self.position && rule.times > 0;
        is_at_break.then(|| {
            rule.times -= 1;
            rule.failure.clone()
        })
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
}

#[async_trait]
impl ProtocolPort for Breaking {
    fn id(&self) -> AdapterId {
        self.inner.id()
    }

    fn handles(&self, locator: &Locator) -> Handles {
        self.inner.handles(locator)
    }

    async fn probe(&self, source: &SourceRef, context: &RequestContext) -> Result<Probe, ProtocolError> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        self.inner.probe(source, context).await
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let position = request.range.start;
        let inner = self.inner.open(request).await?;
        Ok(Box::new(BreakingStream {
            inner,
            position,
            rule: Arc::clone(&self.rule),
        }))
    }
}
