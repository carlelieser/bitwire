use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ByteStream, FailureDetail, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bw_runtime::TokioClock;
use bw_testkit::contract;
use bw_testkit::server::{Fault, FaultServer, Resource};
use bytes::Bytes;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const PATH: &str = "/files/alphabet.txt";

async fn serving() -> (FaultServer, SourceRef) {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    let source = SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::Url(server.url(PATH)),
        state: None,
    };
    (server, source)
}

fn http() -> HttpProtocol {
    HttpProtocol::new(Arc::new(TokioClock)).expect("client builds")
}

fn request(source: &SourceRef, range: Range<u64>, validator: Option<Validator>) -> RangeRequest {
    RangeRequest {
        source: source.clone(),
        context: RequestContext::default(),
        options: RequestOptions::default(),
        range,
        validator,
    }
}

fn failure(error: ProtocolError) -> AdapterFailure {
    match error {
        ProtocolError::Failed(failure) => failure,
        ProtocolError::NeedsInput(_) => panic!("http never asks for input"),
    }
}

async fn open_failure(port: &HttpProtocol, request: RangeRequest) -> AdapterFailure {
    match port.open(request).await {
        Ok(stream) => failure(drain(stream).await.expect_err("the range must fail")),
        Err(error) => failure(error),
    }
}

async fn drain(mut stream: Box<dyn ByteStream>) -> Result<Vec<u8>, ProtocolError> {
    let mut body = Vec::new();
    while let Some(chunk) = stream.next_chunk().await? {
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[tokio::test]
async fn http_meets_the_protocol_contract() {
    let (_server, source) = serving().await;
    let fixture = contract::protocol::Fixture {
        source,
        body: Bytes::from_static(BODY),
    };
    contract::protocol::run(&http(), &fixture).await;
}

#[tokio::test]
async fn probe_reads_ranges_validator_and_name() {
    let (_server, source) = serving().await;

    let probe = http()
        .probe(&source, &RequestContext::default(), RequestOptions::default())
        .await
        .expect("probe");

    assert!(probe.has_ranges, "a 206 reply must count as range support");
    assert_eq!(probe.size, Some(BODY.len() as u64));
    assert_eq!(probe.validator, Some(Validator::StrongEtag("\"v1\"".to_owned())));
    assert_eq!(probe.suggested_name.as_deref(), Some("alphabet.txt"));
}

#[tokio::test]
async fn a_changed_etag_fails_a_resumed_range() {
    let (server, source) = serving().await;
    server.inject(PATH, Fault::ChangeEtag("\"v2\"".to_owned()));
    let stored = Some(Validator::StrongEtag("\"v1\"".to_owned()));

    let failure = open_failure(&http(), request(&source, 10..20, stored)).await;

    assert_eq!(failure.kind, JobErrorKind::RemoteChanged);
    let sent = server.requests().pop().expect("a request");
    assert_eq!(sent.if_range.as_deref(), Some("\"v1\""), "If-Range was not sent");
}

#[tokio::test]
async fn a_forbidden_link_counts_as_expired() {
    let (server, source) = serving().await;
    server.inject(PATH, Fault::Status(403));

    let failure = open_failure(&http(), request(&source, 0..10, None)).await;

    assert_eq!(failure.kind, JobErrorKind::LinkExpired);
}

#[tokio::test]
async fn a_probe_answered_with_an_error_status_carries_it() {
    let (server, source) = serving().await;
    server.inject(PATH, Fault::Status(404));

    let probed = http()
        .probe(&source, &RequestContext::default(), RequestOptions::default())
        .await;

    let failure = failure(probed.expect_err("a 404 fails the probe"));
    assert_eq!(failure.kind, JobErrorKind::NoSource);
    assert_eq!(failure.status, Some(404));
    assert_eq!(failure.detail, None);
}

/// `.invalid` never resolves (RFC 6761), so the lookup fails on any system.
#[tokio::test]
async fn a_host_that_does_not_resolve_is_marked_so() {
    let source = SourceRef {
        locator: Locator::parse("https://bitwire-test.invalid/file.bin").expect("URL"),
        ..serving().await.1
    };

    let probed = http()
        .probe(&source, &RequestContext::default(), RequestOptions::default())
        .await;

    let failure = failure(probed.expect_err("an unresolvable host fails the probe"));
    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.detail, Some(FailureDetail::UnresolvedHost));
    assert_eq!(failure.status, None);
}

#[tokio::test]
async fn too_many_requests_waits_for_retry_after() {
    let (server, source) = serving().await;
    let retry_after = Duration::from_secs(7);
    server.inject(PATH, Fault::TooManyRequests { retry_after });

    let failure = open_failure(&http(), request(&source, 0..10, None)).await;

    assert_eq!(failure.retry, Retry::TransientAfter(retry_after));
}

#[tokio::test]
async fn a_shifted_range_is_refused() {
    let (server, source) = serving().await;
    server.inject(PATH, Fault::WrongRange { shift: 3 });

    let failure = open_failure(&http(), request(&source, 4..12, None)).await;

    assert_eq!(failure.retry, Retry::ChangeSource);
}

#[tokio::test]
async fn an_ignored_range_past_the_start_is_refused() {
    let (server, source) = serving().await;
    server.inject(PATH, Fault::IgnoreRange);

    let failure = open_failure(&http(), request(&source, 4..12, None)).await;

    assert_eq!(failure.kind, JobErrorKind::HttpStatus);
}

#[tokio::test]
async fn a_dropped_connection_is_a_transient_failure() {
    let (server, source) = serving().await;
    server.inject(PATH, Fault::DropAfter(5));

    let failure = open_failure(&http(), request(&source, 0..20, None)).await;

    assert_eq!(
        (failure.kind, failure.retry),
        (JobErrorKind::Network, Retry::Transient)
    );
}

#[tokio::test]
async fn probe_keeps_the_status_and_headers_it_was_answered_with() {
    let (_server, source) = serving().await;

    let probe = http()
        .probe(&source, &RequestContext::default(), RequestOptions::default())
        .await
        .expect("probe");

    let response = probe.response.expect("the response");
    assert_eq!(response.status, 206);
    let etag = response
        .headers
        .iter()
        .find(|header| header.name == "etag")
        .expect("an etag");
    assert_eq!(etag.value.as_deref(), Some("\"v1\""));
}
