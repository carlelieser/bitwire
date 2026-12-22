use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bytes::Bytes;
use url::Url;

/// Serves registered bodies by URL, in small chunks so callers see
/// several reads per range.
#[derive(Debug, Default)]
pub struct MemoryProtocol {
    bodies: Mutex<HashMap<String, Bytes>>,
}

const CHUNK_LEN: usize = 4;

impl MemoryProtocol {
    pub fn serve(&self, locator: &Locator, body: impl Into<Bytes>) {
        self.bodies
            .lock()
            .expect("protocol lock")
            .insert(key(locator), body.into());
    }

    fn body(&self, locator: &Locator) -> Result<Bytes, ProtocolError> {
        let bodies = self.bodies.lock().expect("protocol lock");
        bodies.get(&key(locator)).cloned().ok_or_else(|| {
            AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Fatal, "404 not found")
                .with_status(404)
                .into()
        })
    }
}

fn key(locator: &Locator) -> String {
    format!("{locator:?}")
}

#[async_trait]
impl ProtocolPort for MemoryProtocol {
    fn id(&self) -> AdapterId {
        AdapterId::new("memory")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        let is_served = self
            .bodies
            .lock()
            .expect("protocol lock")
            .contains_key(&key(locator));
        if is_served { Handles::Host } else { Handles::No }
    }

    async fn probe(
        &self,
        source: &SourceRef,
        _: &RequestContext,
        _: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        let body = self.body(&source.locator)?;
        Ok(Probe {
            size: Some(body.len() as u64),
            has_ranges: true,
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let body = self.body(&request.source.locator)?;
        let len = body.len() as u64;
        let start = usize::try_from(request.range.start.min(len)).expect("in-memory body");
        let end = usize::try_from(request.range.end.min(len)).expect("in-memory body");
        let chunks = body
            .slice(start..end.max(start))
            .chunks(CHUNK_LEN)
            .map(Bytes::copy_from_slice)
            .collect();
        Ok(Box::new(Chunks(chunks)))
    }
}

struct Chunks(std::collections::VecDeque<Bytes>);

#[async_trait]
impl ByteStream for Chunks {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        Ok(self.0.pop_front())
    }
    fn content_digests(&self) -> Option<&ContentDigests> {
        None
    }

    fn answered_by(&self) -> Option<&Url> {
        None
    }
}
