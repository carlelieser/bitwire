//! A job's protocol with every stream it opens paced by the limiter.
//! Probes are not paced: they read no body.

use std::sync::Arc;

use async_trait::async_trait;
use bw_core::ids::{AdapterId, JobId, QueueId};
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ByteStream, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bytes::Bytes;
use tokio::sync::Mutex;

use super::Bandwidth;
use super::credit::Credit;

/// What a job's streams share: the limiter, and the line its connections
/// wait in, one piece at a time, with what the job has paid for.
struct Turns {
    bandwidth: Arc<Bandwidth>,
    job: JobId,
    line: Mutex<Credit>,
}

impl Drop for Turns {
    fn drop(&mut self) {
        self.bandwidth.leave(self.job);
    }
}

impl Turns {
    /// Waits until `available` bytes, or as many of them as one piece
    /// holds, may pass; returns how many may.
    async fn take(&self, available: u64) -> u64 {
        let Some(piece) = self.bandwidth.piece(self.job) else {
            return available;
        };
        let bytes = available.min(piece);
        let mut credit = self.line.lock().await;
        self.bandwidth.pass(self.job, bytes, &mut credit).await;
        bytes
    }
}

pub(crate) struct Paced {
    inner: Arc<dyn ProtocolPort>,
    turns: Arc<Turns>,
}

impl Paced {
    /// Paces `job`'s transfer over `inner` under `queue`'s bucket, until
    /// the job moves; ends once this and every stream it opened drop.
    pub fn new(
        bandwidth: &Arc<Bandwidth>,
        (job, queue): (JobId, QueueId),
        inner: Arc<dyn ProtocolPort>,
    ) -> Self {
        bandwidth.join(job, queue);
        let turns = Turns {
            bandwidth: Arc::clone(bandwidth),
            job,
            line: Mutex::new(Credit::default()),
        };
        Self {
            inner,
            turns: Arc::new(turns),
        }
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

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let inner = self.inner.open(request).await?;
        Ok(Box::new(PacedStream {
            inner,
            held: Bytes::new(),
            turns: Arc::clone(&self.turns),
        }))
    }
}

struct PacedStream {
    inner: Box<dyn ByteStream>,
    /// The rest of a chunk read but not yet passed on.
    held: Bytes,
    turns: Arc<Turns>,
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
        let passed = self.turns.take(self.held.len() as u64).await;
        let passed = usize::try_from(passed).expect("at most the held bytes");
        Ok(Some(self.held.split_to(passed)))
    }
}
