//! A stream of [`super::served::Served`]: held at its gate, and failing
//! where it is told to.

use std::sync::Arc;

use async_trait::async_trait;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, ProtocolError, Retry};
use bytes::Bytes;
use tokio::sync::watch;

pub struct Stream {
    pub at: u64,
    pub bytes: Bytes,
    pub gate_at: u64,
    pub gate: watch::Receiver<bool>,
    pub reached: Arc<watch::Sender<bool>>,
    pub fail_at: u64,
    pub digests: Option<ContentDigests>,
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
        if self.at >= self.fail_at {
            let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "connection reset");
            return Err(ProtocolError::Failed(failure));
        }
        let until_gate = self.gate_at.saturating_sub(self.at).max(1);
        let until_failure = self.fail_at.saturating_sub(self.at);
        let length = (64 * 1024)
            .min(self.bytes.len())
            .min(until_gate as usize)
            .min(until_failure as usize);
        self.at += length as u64;
        Ok(Some(self.bytes.split_to(length)))
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        self.digests.as_ref()
    }
}
