//! The gated protocol's streams, and which of them are open, by URL.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, ProtocolError, Retry};
use bw_testkit::fakes::Changes;
use bytes::Bytes;
use tokio::sync::watch;
use url::Url;

const CHUNK: usize = 4 * 1024;

/// Which streams are open, by URL.
#[derive(Default)]
pub(super) struct Streams {
    pub(super) live: HashMap<String, usize>,
    pub(super) peak: usize,
    /// Streams waiting at the gate now.
    pub(super) waiting: usize,
    /// Reports every open, close, and arrival at or departure from the gate.
    pub(super) changes: Changes,
}

impl Streams {
    pub(super) fn opened(&mut self, url: &str) {
        *self.live.entry(url.to_owned()).or_default() += 1;
        self.peak = self.peak.max(self.live.values().sum());
        self.changes.report();
    }
}

/// Counts a stream as open until it is dropped.
pub(super) struct Tracked {
    pub(super) streams: Arc<Mutex<Streams>>,
    pub(super) url: String,
}

impl Tracked {
    pub(super) fn reach_gate(&self) {
        let mut streams = self.streams.lock().expect("lock");
        streams.waiting += 1;
        streams.changes.report();
    }

    pub(super) fn pass_gate(&self) {
        let mut streams = self.streams.lock().expect("lock");
        streams.waiting -= 1;
        streams.changes.report();
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        let mut streams = self.streams.lock().expect("lock");
        if let Some(live) = streams.live.get_mut(&self.url) {
            *live -= 1;
        }
        streams.changes.report();
    }
}

pub(super) struct GatedStream {
    pub(super) body: Bytes,
    pub(super) position: u64,
    pub(super) end: u64,
    pub(super) gate_at: u64,
    pub(super) started_at: u64,
    pub(super) delay: Duration,
    pub(super) is_stalled: bool,
    pub(super) is_holding_start: bool,
    pub(super) is_failing: bool,
    pub(super) gate: watch::Receiver<bool>,
    pub(super) tracked: Tracked,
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
    fn content_digests(&self) -> Option<&ContentDigests> {
        None
    }

    fn answered_by(&self) -> Option<&Url> {
        None
    }
}
