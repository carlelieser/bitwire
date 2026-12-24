//! The protocol the RPC tests run against: [`Example`], serving registered
//! bodies and answering every probe with [`ANSWER`].

use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use bw_core::checksum::Digest;
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::response::ProbeResponse;
use bw_testkit::fakes::{FNV1A_64, MemoryProtocol};
use bytes::Bytes;
use url::Url;

/// Claims every URL of `example.com` and its subdomains: serves registered bodies,
/// answers 404 for the rest, never answers a probe under `/hang/`, so
/// those jobs stay running until a command stops them, never answers a
/// request for a file under `/slow/` other than [`SLOW`] itself, and
/// reports a probe under `/moved/` as redirected to [`MOVED_TO`], and
/// answers a probe under `/unsized/` without a size and stalls once it has
/// sent its body, so a job there holds bytes and no size. Each
/// response under `/bad/` sends other bytes than the last, under a content
/// digest none of them match. A probe under `/quiet/` is answered 503 with
/// `Retry-After: 30`. It counts the probes it gets.
#[derive(Default)]
pub struct Example(pub(super) MemoryProtocol, AtomicU8, AtomicUsize);

impl Example {
    /// Serves `body` at `url`.
    pub fn serve(&self, url: &str, body: &[u8]) {
        let locator = Locator::parse(url).expect("test URL");
        self.0.serve(&locator, body.to_vec());
    }

    /// The probes it got so far, answered or not.
    pub fn probes(&self) -> usize {
        self.2.load(Ordering::SeqCst)
    }
}

pub const HANGING: &str = "https://example.com/hang/file.bin";
pub const SLOW: &str = "https://example.com/slow/file.bin";
pub const BAD: &str = "https://example.com/bad/file.bin";
pub const MOVED: &str = "https://example.com/moved/file.bin";
pub const UNSIZED: &str = "https://example.com/unsized/file.bin";
pub const QUIETING: &str = "https://example.com/quiet/file.bin";
/// Where [`MOVED`] ends, with credentials and a signature in the URL.
pub const MOVED_TO: &str =
    "https://user:hunter2@mirror.example.net:8443/t0ken/file.bin?signature=s3cr3t#part";

/// The headers every probe here is answered with; the cookie is a secret.
pub const ANSWER: [(&str, &[u8]); 2] = [
    ("content-type", b"application/octet-stream"),
    ("set-cookie", b"session=c00k1e-s3cret"),
];

fn hangs(locator: &Locator) -> bool {
    matches!(locator, Locator::Url(url) if url.path().starts_with("/hang/"))
}

fn quiets(locator: &Locator) -> bool {
    matches!(locator, Locator::Url(url) if url.path().starts_with("/quiet/"))
}

fn unavailable() -> ProtocolError {
    let retry = Retry::TransientAfter(Duration::from_secs(30));
    let mut failure = AdapterFailure::new(JobErrorKind::HttpStatus, retry, "503 Service Unavailable");
    failure.status = Some(503);
    ProtocolError::Failed(failure)
}

#[async_trait]
impl ProtocolPort for Example {
    fn id(&self) -> AdapterId {
        AdapterId::new("example")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        let is_example = |host: &str| host == "example.com" || host.ends_with(".example.com");
        let host = match locator {
            Locator::Url(url) => url.host_str(),
            _ => None,
        };
        if host.is_some_and(is_example) {
            Handles::Host
        } else {
            Handles::No
        }
    }

    async fn probe(
        &self,
        source: &SourceRef,
        context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        self.2.fetch_add(1, Ordering::SeqCst);
        if hangs(&source.locator) {
            std::future::pending::<()>().await;
        }
        if quiets(&source.locator) {
            return Err(unavailable());
        }
        let probe = self.0.probe(source, context, options).await?;
        let is_moved = matches!(&source.locator, Locator::Url(url) if url.path().starts_with("/moved/"));
        let redirected_to = is_moved.then(|| Locator::parse(MOVED_TO).expect("test URL"));
        let size = if is_unsized(&source.locator) {
            None
        } else {
            probe.size
        };
        Ok(Probe {
            size,
            redirected_to,
            response: Some(ProbeResponse::capture(206, ANSWER)),
            ..probe
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let locator = request.source.locator.clone();
        let is_slow =
            matches!(&locator, Locator::Url(url) if url.path().starts_with("/slow/") && url.as_str() != SLOW);
        if is_slow {
            std::future::pending::<()>().await;
        }
        let is_bad = matches!(&locator, Locator::Url(url) if url.path().starts_with("/bad/"));
        let range = request.range.clone();
        let stream = self.0.open(request).await?;
        if is_unsized(&locator) {
            return Ok(Box::new(Stalls(stream)));
        }
        if !is_bad {
            return Ok(stream);
        }
        let first = self.1.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Spoiled {
            stream,
            first: Some(first),
            digests: wrong_digest(range),
        }))
    }
}

fn is_unsized(locator: &Locator) -> bool {
    matches!(locator, Locator::Url(url) if url.path().starts_with("/unsized/"))
}

/// A stream that never ends: it stalls after its last chunk.
struct Stalls(Box<dyn ByteStream>);

#[async_trait]
impl ByteStream for Stalls {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        match self.0.next_chunk().await? {
            Some(chunk) => Ok(Some(chunk)),
            None => std::future::pending().await,
        }
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        self.0.content_digests()
    }

    fn answered_by(&self) -> Option<&Url> {
        self.0.answered_by()
    }
}

/// A stream whose first byte is replaced, under a digest of no bytes.
struct Spoiled {
    stream: Box<dyn ByteStream>,
    first: Option<u8>,
    digests: ContentDigests,
}

fn wrong_digest(range: std::ops::Range<u64>) -> ContentDigests {
    ContentDigests {
        covers: range,
        digests: vec![(FNV1A_64.clone(), Digest::from_bytes(vec![0; 8]))],
    }
}

#[async_trait]
impl ByteStream for Spoiled {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        let Some(chunk) = self.stream.next_chunk().await? else {
            return Ok(None);
        };
        let Some(first) = self.first.take() else {
            return Ok(Some(chunk));
        };
        let mut bytes = chunk.to_vec();
        bytes[0] = first;
        Ok(Some(bytes.into()))
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        Some(&self.digests)
    }
    fn answered_by(&self) -> Option<&Url> {
        self.stream.answered_by()
    }
}
