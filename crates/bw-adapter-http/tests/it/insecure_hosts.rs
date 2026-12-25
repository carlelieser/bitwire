//! `tls.insecure_hosts` as each request carries it: a listed host's
//! certificate is not checked, every other host's is, and connections
//! opened one way never carry a request made the other way.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, FailureDetail, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_testkit::fakes::PausedClock;
use bw_testkit::server::{FaultServer, Resource};
use bytes::Bytes;
use url::Url;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const PATH: &str = "/files/alphabet.txt";

async fn serving(server: FaultServer) -> FaultServer {
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    server
}

fn listing(entries: &[&str]) -> RequestOptions {
    RequestOptions {
        insecure_hosts: InsecureHosts::parse(entries.iter().copied()).expect("valid hosts"),
        ..RequestOptions::default()
    }
}

fn whole(url: Url, options: RequestOptions) -> RangeRequest {
    RangeRequest {
        source: SourceRef {
            id: SourceId::from_parts(1, 1),
            resource: ResourceId::from_parts(1, 2),
            locator: Locator::Url(url),
            state: None,
        },
        context: RequestContext::default(),
        options,
        range: 0..BODY.len() as u64,
        validator: None,
    }
}

fn failure(error: ProtocolError) -> AdapterFailure {
    match error {
        ProtocolError::Failed(failure) => failure,
        ProtocolError::NeedsInput(_) => panic!("http never asks for input"),
    }
}

async fn read(port: &HttpProtocol, request: RangeRequest) -> Result<Vec<u8>, AdapterFailure> {
    let mut stream = port.open(request).await.map_err(failure)?;
    let mut body = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.map_err(failure)? {
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn http() -> HttpProtocol {
    HttpProtocol::new(Arc::new(PausedClock::default())).expect("client builds")
}

#[tokio::test(start_paused = true)]
async fn a_self_signed_certificate_fails_unless_its_host_is_listed() {
    let server = serving(FaultServer::start_self_signed().await).await;
    let port = http();

    let refused = read(&port, whole(server.url(PATH), RequestOptions::default()))
        .await
        .expect_err("an unlisted self-signed host fails");
    let listed = read(&port, whole(server.url(PATH), listing(&["127.0.0.1"]))).await;

    assert_eq!(refused.kind, JobErrorKind::Tls, "{}", refused.message);
    let detail = Some(FailureDetail::UntrustedCertificate);
    assert_eq!(refused.detail, detail, "{}", refused.message);
    assert_eq!(listed.expect("a listed host downloads"), BODY);
}

#[tokio::test(start_paused = true)]
async fn another_name_for_the_same_server_is_not_covered() {
    let server = serving(FaultServer::start_self_signed().await).await;

    let other_name = read(&http(), whole(server.url(PATH), listing(&["localhost"])))
        .await
        .expect_err("127.0.0.1 is not localhost");

    assert_eq!(other_name.kind, JobErrorKind::Tls, "{}", other_name.message);
}

#[tokio::test(start_paused = true)]
async fn a_connection_made_without_checks_is_not_reused_once_the_host_is_removed() {
    let server = serving(FaultServer::start_self_signed().await).await;
    let port = http();
    let listed = listing(&["127.0.0.1"]);
    port.probe(
        &whole(server.url(PATH), listed.clone()).source,
        &RequestContext::default(),
        listed,
    )
    .await
    .expect("a listed host answers the probe");
    assert_eq!(server.connections().accepted, 1);

    let removed = read(&port, whole(server.url(PATH), RequestOptions::default()))
        .await
        .expect_err("the host is no longer listed");

    assert_eq!(removed.kind, JobErrorKind::Tls, "{}", removed.message);
    assert_eq!(server.connections().accepted, 2, "a new connection was checked");
}

#[tokio::test(start_paused = true)]
async fn a_checked_connection_is_not_reused_for_a_listed_host() {
    let server = serving(FaultServer::start_tls().await).await;
    let port = HttpProtocol::trusting(
        server.root_certificate().into_iter().collect(),
        Arc::new(PausedClock::default()),
    )
    .expect("client builds");
    let checked = || whole(server.url(PATH), RequestOptions::default());
    let unchecked = || whole(server.url(PATH), listing(&["127.0.0.1"]));

    assert_eq!(read(&port, checked()).await.expect("trusted CA"), BODY);
    assert_eq!(read(&port, unchecked()).await.expect("listed host"), BODY);
    assert_eq!(
        server.connections().accepted,
        2,
        "listing the host opened its own connection"
    );
    assert_eq!(read(&port, checked()).await.expect("trusted CA"), BODY);
    assert_eq!(read(&port, unchecked()).await.expect("listed host"), BODY);

    assert_eq!(
        server.connections().accepted,
        2,
        "each kind reuses its own connection"
    );
}
