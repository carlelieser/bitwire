use std::ops::Range;
use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{ByteStream, FailureDetail, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::time::Timestamp;
use bw_runtime::TokioClock;
use bw_testkit::fakes::ManualClock;
use bw_testkit::server::{Fault, FaultServer, Gate, Resource};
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

/// Fetches after holding every range until all of them have arrived, so
/// the overlap cannot depend on task scheduling.
async fn fetch_all_held(
    server: &FaultServer,
    port: &HttpProtocol,
    source: &SourceRef,
    ranges: Vec<Range<u64>>,
) -> Vec<Vec<u8>> {
    let gates: Vec<Gate> = (0..ranges.len()).map(|_| Gate::new()).collect();
    for gate in &gates {
        server.inject(
            PATH,
            Fault::Held {
                after: 0,
                gate: gate.clone(),
            },
        );
    }
    let fetching = tokio::spawn({
        let (port, source) = (port.clone(), source.clone());
        async move { fetch_all(&port, &source, &ranges).await }
    });
    for gate in &gates {
        gate.held().await;
    }
    gates.iter().for_each(Gate::open);
    fetching.await.expect("fetch task")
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

    let parts = fetch_all_held(&server, &port, &source, quarters(data.len() as u64)).await;

    assert_eq!(parts.concat(), data.to_vec());
    let requests = server.requests();
    assert!(
        requests
            .iter()
            .all(|request| request.version == http::Version::HTTP_2),
        "{requests:?}"
    );
    server.wait_for_accepted(1).await;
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
    let detail = Some(FailureDetail::UntrustedCertificate);
    assert_eq!(failure.detail, detail, "{}", failure.message);
}

/// A server that caps each connection's rate cannot cap the total when
/// every range has a connection of its own: all four ranges are open and
/// sending at once. Each server gate holds one response until the test
/// opens it, and the clock never moves, so no timer decides the outcome.
#[tokio::test]
async fn each_range_streams_on_its_own_connection_at_once() {
    let server = FaultServer::start().await;
    let data = body(64 * KIB);
    server.serve(PATH, Resource::new(data.clone()));
    let gates: Vec<Gate> = (0..4).map(|_| Gate::new()).collect();
    for gate in &gates {
        let fault = Fault::Held {
            after: 0,
            gate: gate.clone(),
        };
        server.inject(PATH, fault);
    }
    let source = source(&server);
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let port = HttpProtocol::new(clock).expect("client builds");

    let fetching = tokio::spawn({
        let ranges = quarters(data.len() as u64);
        async move { fetch_all(&port, &source, &ranges).await }
    });
    for gate in &gates {
        gate.held().await;
    }
    let connections = server.connections();
    gates.iter().for_each(Gate::open);
    let parts = fetching.await.expect("fetch task");

    assert_eq!(
        (connections.open, connections.in_flight),
        (4, 4),
        "{connections:?}"
    );
    assert_eq!(parts.concat(), data.to_vec());
}
