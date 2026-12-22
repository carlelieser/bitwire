//! A stream of [`super::served::Served`]: held at its gate, and failing
//! where it is told to.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, ProtocolError, Retry};
use bytes::Bytes;
use tokio::sync::watch;

use super::served_ends::EndGate;
use url::Url;

/// A link that drops every `every` bytes it carries, whichever stream
/// carries them.
#[derive(Debug)]
pub struct Dropping {
    pub every: u64,
    delivered: AtomicU64,
    drops: AtomicU64,
}

impl Dropping {
    pub fn new(every: u64) -> Self {
        Self {
            every,
            delivered: AtomicU64::new(0),
            drops: AtomicU64::new(0),
        }
    }

    pub fn drops(&self) -> u64 {
        self.drops.load(Ordering::SeqCst)
    }

    /// How many bytes may go before the next drop; zero drops the stream now.
    fn allowance(&self) -> u64 {
        let next = (self.drops() + 1).saturating_mul(self.every);
        let left = next.saturating_sub(self.delivered.load(Ordering::SeqCst));
        if left == 0 {
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
        left
    }

    fn carried(&self, bytes: u64) {
        self.delivered.fetch_add(bytes, Ordering::SeqCst);
    }
}

pub struct Stream {
    pub at: u64,
    pub bytes: Bytes,
    pub gate_at: u64,
    pub gate: watch::Receiver<bool>,
    pub reached: Arc<watch::Sender<bool>>,
    pub fail_at: u64,
    pub digests: Option<ContentDigests>,
    pub dropping: Arc<Dropping>,
    pub end_gate: Option<EndGate>,
}

fn reset() -> ProtocolError {
    let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "connection reset");
    ProtocolError::Failed(failure)
}

#[async_trait]
impl ByteStream for Stream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        if self.bytes.is_empty() {
            return Ok(None);
        }
        if self.at >= self.gate_at {
            self.reached.send_replace(true);
            // A closed sender leaves the stream held, as an engine stop expects.
            if self.gate.wait_for(|is_open| *is_open).await.is_err() {
                std::future::pending::<()>().await;
            }
        }
        if self.bytes.len() == 1
            && let Some(gate) = self.end_gate.take()
        {
            gate.wait().await;
        }
        let allowance = self.dropping.allowance();
        if self.at >= self.fail_at || allowance == 0 {
            return Err(reset());
        }
        let until_gate = self.gate_at.saturating_sub(self.at).max(1);
        let until_failure = self.fail_at.saturating_sub(self.at);
        let before_end_gate = match self.end_gate {
            Some(_) => self.bytes.len() - 1,
            None => usize::MAX,
        };
        let length = (64 * 1024)
            .min(self.bytes.len())
            .min(until_gate as usize)
            .min(until_failure as usize)
            .min(before_end_gate)
            .min(usize::try_from(allowance).unwrap_or(usize::MAX));
        self.at += length as u64;
        self.dropping.carried(length as u64);
        Ok(Some(self.bytes.split_to(length)))
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        self.digests.as_ref()
    }
    fn answered_by(&self) -> Option<&Url> {
        None
    }
}
