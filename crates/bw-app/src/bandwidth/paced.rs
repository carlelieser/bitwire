//! A job's gateway with every stream it opens paced by the limiter.
//! Probes are not paced: they read no body.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ids::JobId;
use bw_core::ports::{ByteStream, ContentDigests, JobRecord, ProtocolError};
use bytes::Bytes;

use super::Bandwidth;
use super::turns::{Quantum, Reader, Turns};
use crate::caps::Permit;
use crate::gateway::{Ask, Gateway, Response};
use url::Url;

pub(crate) struct Paced {
    inner: Gateway,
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
    pub fn new(bandwidth: &Arc<Bandwidth>, job: &JobRecord, inner: Gateway) -> Self {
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

    /// Opens `ask` under `permit`, paced.
    pub async fn open<'p>(&self, permit: &'p mut Permit, ask: Ask) -> Result<Response<'p>, ProtocolError> {
        let left = ask.range.end.saturating_sub(ask.range.start);
        let response = self.inner.open(permit, ask).await?;
        let reader = Reader {
            quantum: Quantum::default(),
            left,
        };
        let turns = Arc::clone(&self.turns);
        Ok(response.map(|inner| {
            Box::new(PacedStream {
                inner,
                held: Bytes::new(),
                turns,
                reader,
            })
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
