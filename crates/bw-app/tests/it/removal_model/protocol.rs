//! The model's source: each link serves half its body, then holds until
//! the model lets that link finish; a link can fail its next open.

use std::sync::{Arc, Mutex};

use super::det::{HashSet, Signal};

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bytes::Bytes;
use url::Url;

const CHUNK: u64 = 32 * 1024;
/// Two blocks of the segment map, well under a segment worth a second
/// connection: one connection fetches it all.
pub const SIZE: u64 = 2 * bw_core::segment::BLOCK_SIZE;
/// What a held stream has delivered while it waits: a whole block, so a
/// job stopped there resumes with what its part holds, and checks it.
const HELD_AT: u64 = bw_core::segment::BLOCK_SIZE;

#[derive(Default)]
pub struct ModelProtocol {
    /// Links whose streams run to their end.
    released: Arc<Signal<HashSet<String>>>,
    failing: Mutex<HashSet<String>>,
}

impl ModelProtocol {
    /// Lets every stream of `url` finish, now and later.
    pub fn finish(&self, url: &str) {
        self.released.modify(|released| {
            released.insert(url.to_owned());
        });
    }

    /// The next open of `url` fails as a busy server does.
    pub fn fail_next_open(&self, url: &str) {
        self.failing.lock().expect("failing").insert(url.to_owned());
    }
}

#[async_trait]
impl ProtocolPort for ModelProtocol {
    fn id(&self) -> AdapterId {
        AdapterId::new("model")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        match locator {
            Locator::Url(_) => Handles::Scheme,
            _ => Handles::No,
        }
    }

    async fn probe(
        &self,
        source: &SourceRef,
        _context: &RequestContext,
        _options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        let link = source.locator.to_string();
        let name = link.rsplit('/').next().unwrap_or("file.bin").to_owned();
        Ok(Probe {
            size: Some(SIZE),
            has_ranges: true,
            validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
            suggested_name: Some(name),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let url = request.source.locator.to_string();
        if self.failing.lock().expect("failing").remove(&url) {
            let busy = AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Transient, "HTTP 503");
            return Err(busy.into());
        }
        Ok(Box::new(HeldStream {
            position: request.range.start,
            end: request.range.end.min(SIZE),
            released: Arc::clone(&self.released),
            url,
        }))
    }
}

struct HeldStream {
    position: u64,
    end: u64,
    released: Arc<Signal<HashSet<String>>>,
    url: String,
}

#[async_trait]
impl ByteStream for HeldStream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        if self.position >= self.end {
            return Ok(None);
        }
        if self.position >= HELD_AT {
            let url = self.url.clone();
            self.released.wait_for(|released| released.contains(&url)).await;
        }
        let end = (self.position + CHUNK).min(self.end);
        let chunk = vec![
            u8::try_from(self.position / CHUNK).expect("small");
            usize::try_from(end - self.position).expect("small")
        ];
        self.position = end;
        Ok(Some(Bytes::from(chunk)))
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        None
    }

    fn answered_by(&self) -> Option<&Url> {
        None
    }
}
