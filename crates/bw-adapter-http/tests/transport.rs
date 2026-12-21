//! Concurrent ranges: HTTP/2 multiplexing, rate-capped servers, and TLS trust.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{ByteStream, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_runtime::TokioClock;
use bw_testkit::server::{FaultServer, Resource};
use bytes::Bytes;

const PATH: &str = "/files/data.bin";
const KIB: u64 = 1024;

fn body(len: u64) -> Bytes {
    (0..len).map(|offset| (offset % 251) as u8).collect()
}

fn source(server: &FaultServer) -> SourceRef {
    SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::Url(server.url(PATH)),
        state: None,
    }
}

fn request(source: &SourceRef, range: Range<u64>) -> RangeRequest {
    RangeRequest {
        source: source.clone(),
        context: RequestContext::default(),
        options: RequestOptions::default(),
        range,
        validator: None,
    }
}

async fn drain(mut stream: Box<dyn ByteStream>) -> Result<Vec<u8>, ProtocolError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next_chunk().await? {
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Fetches `ranges` at once and returns them in order.
async fn fetch_all(port: &HttpProtocol, source: &SourceRef, ranges: &[Range<u64>]) -> Vec<Vec<u8>> {
    let tasks: Vec<_> = ranges
        .iter()
        .map(|range| {
            let (port, request) = (port.clone(), request(source, range.clone()));
            tokio::spawn(async move {
                let stream = port.open(request).await.expect("range opens");
                drain(stream).await.expect("range completes")
            })
        })
        .collect();
    let mut parts = Vec::new();
    for task in tasks {
        parts.push(task.await.expect("fetch task"));
    }
    parts
}

fn quarters(len: u64) -> Vec<Range<u64>> {
    (0..4).map(|part| part * len / 4..(part + 1) * len / 4).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn https_ranges_share_one_http2_connection() {
    let server = FaultServer::start_tls().await;
    let data = body(2048 * KIB);
    server.serve(PATH, Resource::new(data.clone()));
    let source = source(&server);
    let port = HttpProtocol::trusting(
        server.root_certificate().into_iter().collect(),
        Arc::new(TokioClock),
    )
    .expect("client builds");
    port.probe(&source, &RequestContext::default(), RequestOptions::default())
        .await
        .expect("probe connects");

    let parts = fetch_all(&port, &source, &quarters(data.len() as u64)).await;

    assert_eq!(parts.concat(), data.to_vec());
    let requests = server.requests();
    assert!(
        requests
            .iter()
            .all(|request| request.version == http::Version::HTTP_2),
        "{requests:?}"
    );
    let connections = server.connections();
    assert_eq!(
        connections.accepted, 1,
        "ranges multiplex on the probe's connection"
    );
    assert!(connections.peak_in_flight >= 2, "ranges overlap: {connections:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_certificate_from_an_unknown_ca_is_refused() {
    let server = FaultServer::start_tls().await;
    server.serve(PATH, Resource::new(body(KIB)));
    let port = HttpProtocol::new(Arc::new(TokioClock)).expect("client builds");

    let error = port
        .probe(
            &source(&server),
            &RequestContext::default(),
            RequestOptions::default(),
        )
        .await
        .expect_err("an untrusted certificate must fail");

    let ProtocolError::Failed(failure) = error else {
        panic!("http never asks for input");
    };
    assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rate_cap_holds_each_connection_and_not_the_total() {
    const RATE: u64 = 1024 * KIB;
    let server = FaultServer::start().await;
    let data = body(1024 * KIB);
    server.serve(PATH, Resource::new(data.clone()));
    server.limit_rate(Some(RATE));
    let source = source(&server);
    let port = HttpProtocol::new(Arc::new(TokioClock)).expect("client builds");

    let started = Instant::now();
    let parts = fetch_all(&port, &source, &quarters(data.len() as u64)).await;
    let elapsed = started.elapsed();

    assert_eq!(parts.concat(), data.to_vec());
    let one_connection = Duration::from_secs_f64(data.len() as f64 / RATE as f64);
    assert!(
        elapsed >= one_connection / 4 - Duration::from_millis(50),
        "each response is capped: {elapsed:?}"
    );
    assert!(
        elapsed < one_connection * 3 / 4,
        "four connections beat one: {elapsed:?}"
    );
    assert_eq!(
        server.connections().peak_open,
        4,
        "HTTP/1.1 needs a connection per range"
    );
}
