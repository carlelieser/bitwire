//! Ports are used as trait objects; these tests implement each one with an
//! in-memory fake to pin down object safety and the default behaviors.

use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use mime::Mime;

use bw_core::checksum::{Algorithm, Digest};
use bw_core::ids::{AdapterId, JobId, QueueId, ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{
    AdapterFailure, ByteStream, ContentDigests, DomainEvent, EventSink, Hasher, Probe, ProtocolError,
    ProtocolPort, Resolution, ResolveError, ResolveRequest, ResolvedResource, ResolverPort, Retry,
    SignatureCheck, Signer, VerifyError, VerifyPort,
};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef, SourceState};
use url::Url;

struct ChunkStream(Vec<Bytes>);

#[async_trait]
impl ByteStream for ChunkStream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        Ok((!self.0.is_empty()).then(|| self.0.remove(0)))
    }
    fn content_digests(&self) -> Option<&ContentDigests> {
        None
    }

    fn answered_by(&self) -> Option<&Url> {
        None
    }
}

/// Serves a fixed body, honoring the requested range.
struct FixedBody(&'static [u8]);

#[async_trait]
impl ProtocolPort for FixedBody {
    fn id(&self) -> AdapterId {
        AdapterId::new("fixed")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        match locator {
            Locator::Url(_) => Handles::Scheme,
            _ => Handles::No,
        }
    }

    async fn probe(
        &self,
        _: &SourceRef,
        _: &RequestContext,
        _: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        Ok(Probe {
            size: Some(self.0.len() as u64),
            has_ranges: true,
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let end = request.range.end.min(self.0.len() as u64);
        let body = Bytes::from_static(self.0).slice(request.range.start as usize..end as usize);
        let chunks = body.chunks(2).map(Bytes::copy_from_slice).collect();
        Ok(Box::new(ChunkStream(chunks)))
    }
}

struct DeclinesEverything;

#[async_trait]
impl ResolverPort for DeclinesEverything {
    fn id(&self) -> AdapterId {
        AdapterId::new("declines")
    }

    fn handles(&self, _: &Locator) -> Handles {
        Handles::No
    }

    async fn resolve(&self, _: ResolveRequest) -> Result<Resolution, ResolveError> {
        Err(ResolveError::NotApplicable)
    }
}

/// Sums bytes; enough to show `finish` consumes the boxed hasher.
struct ByteSum(u8);

impl Hasher for ByteSum {
    fn update(&mut self, data: &[u8]) {
        self.0 = data.iter().fold(self.0, |sum, byte| sum.wrapping_add(*byte));
    }

    fn finish(self: Box<Self>) -> Digest {
        Digest::from_bytes(vec![self.0])
    }
}

struct SumVerifier {
    algorithms: Vec<Algorithm>,
    schemes: Vec<String>,
}

#[async_trait]
impl VerifyPort for SumVerifier {
    fn id(&self) -> AdapterId {
        AdapterId::new("sum")
    }

    fn algorithms(&self) -> &[Algorithm] {
        &self.algorithms
    }

    fn signature_schemes(&self) -> &[String] {
        &self.schemes
    }

    async fn hasher(&self, algorithm: &Algorithm) -> Result<Box<dyn Hasher>, VerifyError> {
        if self.algorithms.contains(algorithm) {
            return Ok(Box::new(ByteSum(0)));
        }
        Err(VerifyError::UnsupportedAlgorithm(algorithm.clone()))
    }

    async fn hash(&self, mut hasher: Box<dyn Hasher>, chunks: Vec<bytes::Bytes>) -> Box<dyn Hasher> {
        for chunk in &chunks {
            hasher.update(chunk);
        }
        hasher
    }

    async fn verify_signature(&self, check: SignatureCheck) -> Result<Signer, VerifyError> {
        Err(VerifyError::UnsupportedScheme(check.scheme))
    }
}

#[derive(Default)]
struct RecordingSink(Mutex<Vec<DomainEvent>>);

impl EventSink for RecordingSink {
    fn publish(&self, event: DomainEvent) {
        self.0.lock().unwrap().push(event);
    }
}

fn source() -> SourceRef {
    SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::parse("https://example.com/file").unwrap(),
        state: None,
    }
}

async fn drain(mut stream: Box<dyn ByteStream>) -> Vec<u8> {
    let mut body = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.expect("chunk") {
        body.extend_from_slice(&chunk);
    }
    body
}

#[test]
fn protocol_port_streams_the_requested_range() {
    let port: Box<dyn ProtocolPort> = Box::new(FixedBody(b"0123456789"));
    let request = RangeRequest {
        source: source(),
        context: RequestContext::default(),
        options: RequestOptions::default(),
        range: 3..8,
        validator: None,
    };

    let body = pollster::block_on(async { drain(port.open(request).await.unwrap()).await });

    assert_eq!(body, b"34567");
}

#[test]
fn protocol_port_reports_size_from_probe() {
    let port: Box<dyn ProtocolPort> = Box::new(FixedBody(b"0123456789"));

    let probe =
        pollster::block_on(port.probe(&source(), &RequestContext::default(), RequestOptions::default()))
            .unwrap();

    assert_eq!(probe.size, Some(10));
    assert!(probe.has_ranges);
}

#[test]
fn resolvers_ignore_mime_types_unless_they_opt_in() {
    let resolver: Box<dyn ResolverPort> = Box::new(DeclinesEverything);
    let metalink: Mime = "application/metalink4+xml".parse().unwrap();

    assert!(!resolver.handles_mime(&metalink));
}

#[test]
fn resolver_can_decline_an_input() {
    let resolver: Box<dyn ResolverPort> = Box::new(DeclinesEverything);
    let request = ResolveRequest {
        input: Locator::parse("https://example.com/page").unwrap(),
        context: RequestContext::default(),
        probed_mime: None,
        depth: 0,
    };

    let result = pollster::block_on(resolver.resolve(request));

    assert_eq!(result, Err(ResolveError::NotApplicable));
}

#[test]
fn resolved_resource_starts_with_nothing_known() {
    let locator = Locator::parse("https://example.com/a.iso").unwrap();

    let resource = ResolvedResource::new("a.iso", locator);

    assert_eq!(resource.size, None);
    assert!(resource.checksums.is_empty() && resource.mirrors.is_empty());
    assert!(!resource.is_resolvable);
}

#[test]
fn verifier_hashes_with_supported_algorithms_only() {
    let verifier: Box<dyn VerifyPort> = Box::new(SumVerifier {
        algorithms: vec![Algorithm::from_name("sum8")],
        schemes: Vec::new(),
    });

    let mut hasher = pollster::block_on(verifier.hasher(&Algorithm::from_name("sum8"))).unwrap();
    hasher.update(&[1, 2]);
    hasher.update(&[3]);
    let unsupported = pollster::block_on(verifier.hasher(&Algorithm::Sha256));

    assert_eq!(hasher.finish().as_bytes(), [6]);
    assert!(matches!(
        unsupported,
        Err(VerifyError::UnsupportedAlgorithm(Algorithm::Sha256))
    ));
}

#[test]
fn event_sink_receives_published_events() {
    let sink = RecordingSink::default();
    let event = DomainEvent::JobAdded {
        job: JobId::from_parts(1, 1),
        queue: QueueId::from_parts(1, 2),
    };

    let port: &dyn EventSink = &sink;
    port.publish(event.clone());

    assert_eq!(*sink.0.lock().unwrap(), vec![event]);
}

#[test]
fn only_fatal_failures_are_not_retried() {
    let fatal = AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Fatal, "404");
    let later = AdapterFailure::new(
        JobErrorKind::HttpStatus,
        Retry::TransientAfter(Duration::from_secs(30)),
        "503",
    );

    assert!(!fatal.is_retryable());
    assert!(later.is_retryable());
}

#[test]
fn source_state_debug_shows_only_its_length() {
    let state = SourceState(b"session-token".to_vec());

    assert_eq!(format!("{state:?}"), "SourceState(13 bytes)");
}
