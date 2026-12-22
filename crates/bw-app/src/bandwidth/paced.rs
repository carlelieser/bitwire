//! A job's protocol with every stream it opens paced by the limiter.
//! Probes are not paced: they read no body.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ids::{AdapterId, JobId, SourceId};
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ByteStream, ContentDigests, JobRecord, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bytes::Bytes;

use super::Bandwidth;
use super::turns::{Quantum, Reader, Turns};
use url::Url;

pub(crate) struct Paced {
    inner: Arc<dyn ProtocolPort>,
    turns: Arc<Turns>,
    pace: Pace,
}

/// What the limiter tells a job's connections about its pace.
#[derive(Clone)]
pub(crate) struct Pace {
    bandwidth: Arc<Bandwidth>,
    job: JobId,
}

impl Pace {
    /// How many times a piece of the job waited for the limiter.
    pub fn waits(&self) -> u64 {
        self.bandwidth.waits(self.job)
    }

    /// Under a limit, the most connections the job runs so each still
    /// receives a piece every `every`; `None` without a limit.
    pub fn most_connections(&self, every: Duration) -> Option<usize> {
        self.bandwidth.most_connections(self.job, every)
    }
}

impl Paced {
    /// Paces `job`'s transfer over `inner` under its own limit and its
    /// queue's bucket, until the job moves; ends once this and every
    /// stream it opened drop.
    pub fn new(bandwidth: &Arc<Bandwidth>, job: &JobRecord, inner: Arc<dyn ProtocolPort>) -> Self {
        let changes = bandwidth.join(job);
        let pace = Pace {
            bandwidth: Arc::clone(bandwidth),
            job: job.id,
        };
        Self {
            inner,
            turns: Arc::new(Turns::new(bandwidth, job.id, changes)),
            pace,
        }
    }

    pub fn pace(&self) -> Pace {
        self.pace.clone()
    }
}

#[async_trait]
impl ProtocolPort for Paced {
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
        self.inner.probe(source, context, options).await
    }

    fn release(&self, source: SourceId) {
        self.inner.release(source);
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let left = request.range.end.saturating_sub(request.range.start);
        let inner = self.inner.open(request).await?;
        let reader = Reader {
            quantum: Quantum::default(),
            left,
        };
        Ok(Box::new(PacedStream {
            inner,
            held: Bytes::new(),
            turns: Arc::clone(&self.turns),
            reader,
        }))
    }
}

struct PacedStream {
    inner: Box<dyn ByteStream>,
    /// The rest of a chunk read but not yet passed on.
    held: Bytes,
    turns: Arc<Turns>,
    reader: Reader,
}

impl Drop for PacedStream {
    fn drop(&mut self) {
        self.turns.keep(self.reader.quantum);
    }
}

#[async_trait]
impl ByteStream for PacedStream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        if self.held.is_empty() {
            let Some(chunk) = self.inner.next_chunk().await? else {
                return Ok(None);
            };
            self.held = chunk;
        }
        let passed = self.turns.take(self.held.len() as u64, &mut self.reader).await;
        let passed = usize::try_from(passed).expect("at most the held bytes");
        Ok(Some(self.held.split_to(passed)))
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        self.inner.content_digests()
    }

    fn answered_by(&self) -> Option<&Url> {
        self.inner.answered_by()
    }
}
