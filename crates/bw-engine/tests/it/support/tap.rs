//! The HTTP adapter with a count of the requests the engine made through it
//! and the body bytes it handed the engine, so a test can wait until those
//! reached the server and the bytes the server sent reached the engine.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use bw_core::ids::{AdapterId, SourceId};
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_testkit::fakes::Changes;
use bytes::Bytes;
use tokio::sync::watch;
use url::Url;

/// Requests made and bytes delivered so far, reported on every change.
#[derive(Debug, Default)]
struct Counts {
    requests: AtomicU64,
    bytes: AtomicU64,
    changes: Changes,
}

impl Counts {
    fn add(&self, bytes: u64) {
        self.bytes.fetch_add(bytes, Ordering::SeqCst);
        self.changes.report();
    }

    fn request(&self) {
        self.requests.fetch_add(1, Ordering::SeqCst);
        self.changes.report();
    }
}

pub struct Tap {
    inner: Arc<dyn ProtocolPort>,
    counts: Arc<Counts>,
}

impl Tap {
    pub fn new(inner: Arc<dyn ProtocolPort>) -> Self {
        Self {
            inner,
            counts: Arc::default(),
        }
    }

    /// Body bytes the engine has received, its probes' included.
    pub fn delivered(&self) -> u64 {
        self.counts.bytes.load(Ordering::SeqCst)
    }

    /// Probes and range requests the engine has made.
    pub fn requests(&self) -> u64 {
        self.counts.requests.load(Ordering::SeqCst)
    }

    /// Sees every change to [`Tap::requests`] and [`Tap::delivered`]
    /// after this call.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.counts.changes.subscribe()
    }
}

#[async_trait]
impl ProtocolPort for Tap {
    fn id(&self) -> AdapterId {
        self.inner.id()
    }

    fn handles(&self, locator: &Locator) -> Handles {
        self.inner.handles(locator)
    }

    /// A probe asks for the first byte, which the server sends with the
    /// headers the probe answers from: it counts as delivered.
    async fn probe(
        &self,
        source: &SourceRef,
        context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        self.counts.request();
        let probe = self.inner.probe(source, context, options).await?;
        if probe.has_ranges {
            self.counts.add(1);
        }
        Ok(probe)
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        self.counts.request();
        let inner = self.inner.open(request).await?;
        let counts = Arc::clone(&self.counts);
        Ok(Box::new(Tapped { inner, counts }))
    }

    fn release(&self, source: SourceId) {
        self.inner.release(source);
    }
}

struct Tapped {
    inner: Box<dyn ByteStream>,
    counts: Arc<Counts>,
}

#[async_trait]
impl ByteStream for Tapped {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        let chunk = self.inner.next_chunk().await?;
        if let Some(bytes) = &chunk {
            self.counts.add(bytes.len() as u64);
        }
        Ok(chunk)
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        self.inner.content_digests()
    }

    fn answered_by(&self) -> Option<&Url> {
        self.inner.answered_by()
    }
}
