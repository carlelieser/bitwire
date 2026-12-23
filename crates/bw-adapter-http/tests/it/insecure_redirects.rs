//! `tls.insecure_hosts` across redirects: each hop is checked on its own
//! host, and secrets still go only to the origin they were captured for
//! (ARCHITECTURE §12.3). The servers answer `localhost` and `127.0.0.1`, so
//! one is named each way to put the two hops on different hosts.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, Secret, SourceRef};
use bw_testkit::fakes::PausedClock;
use bw_testkit::server::{FaultServer, Recorded, Redirect, Resource};
use bytes::Bytes;
use url::Url;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const START: &str = "/start";
const PATH: &str = "/files/alphabet.txt";
const SECRET_HEADERS: [&str; 2] = ["cookie", "authorization"];

fn listing(entries: &[&str]) -> RequestOptions {
    RequestOptions {
        insecure_hosts: InsecureHosts::parse(entries.iter().copied()).expect("valid hosts"),
        ..RequestOptions::default()
    }
}

fn whole(url: Url, options: RequestOptions) -> RangeRequest {
    let origin = Some(url.origin());
    RangeRequest {
        source: SourceRef {
            id: SourceId::from_parts(1, 1),
            resource: ResourceId::from_parts(1, 2),
            locator: Locator::Url(url),
            state: None,
        },
        context: RequestContext {
            cookies: Some(Secret::new("session=abc")),
            headers: vec![("Authorization".to_owned(), Secret::new("Bearer token"))],
            origin,
            ..RequestContext::default()
        },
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

fn carried(request: &Recorded) -> Vec<&'static str> {
    SECRET_HEADERS
        .into_iter()
        .filter(|name| request.header(name).is_some())
        .collect()
}

fn named(server: &FaultServer, host: &str, path: &str) -> Url {
    let mut url = server.url(path);
    url.set_host(Some(host)).expect("a valid host");
    url
}

/// `from` answers [`START`] with a redirect to [`PATH`] on `to`, named `host`.
fn redirect(from: &FaultServer, to: &FaultServer, host: &str) {
    to.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    from.redirect(START, Redirect::new(302, named(to, host, PATH).as_str()));
}

#[tokio::test(start_paused = true)]
async fn a_listed_host_redirecting_to_an_unlisted_self_signed_one_fails_there() {
    let start = FaultServer::start_self_signed().await;
    let target = FaultServer::start_self_signed().await;
    redirect(&start, &target, "localhost");
    let port = HttpProtocol::new(Arc::new(PausedClock::default())).expect("client builds");

    let refused = read(&port, whole(start.url(START), listing(&["127.0.0.1"])))
        .await
        .expect_err("localhost is not listed");

    assert_eq!(refused.kind, JobErrorKind::Tls, "{}", refused.message);
    assert_eq!(start.requests().len(), 1, "the listed host was reached");
    assert_eq!(
        target.connections().accepted,
        1,
        "the target was asked to connect"
    );
    assert!(target.requests().is_empty(), "and refused before any request");
}

#[tokio::test(start_paused = true)]
async fn the_same_redirect_completes_once_both_hosts_are_listed_without_moving_secrets() {
    let start = FaultServer::start_self_signed().await;
    let target = FaultServer::start_self_signed().await;
    redirect(&start, &target, "localhost");
    let port = HttpProtocol::new(Arc::new(PausedClock::default())).expect("client builds");

    let body = read(
        &port,
        whole(start.url(START), listing(&["127.0.0.1", "localhost"])),
    )
    .await;

    assert_eq!(body.expect("both hosts are listed"), BODY);
    assert_eq!(carried(&start.requests()[0]), SECRET_HEADERS);
    assert_eq!(
        carried(&target.requests()[0]),
        Vec::<&str>::new(),
        "another origin"
    );
}

#[tokio::test(start_paused = true)]
async fn a_checked_origin_reaches_a_self_signed_host_only_when_that_host_is_listed() {
    let start = FaultServer::start_tls().await;
    let target = FaultServer::start_self_signed().await;
    redirect(&start, &target, "127.0.0.1");
    let roots = start.root_certificate().into_iter().collect();
    let port = HttpProtocol::trusting(roots, Arc::new(PausedClock::default())).expect("client builds");
    let from = named(&start, "localhost", START);

    let unlisted = read(&port, whole(from.clone(), RequestOptions::default()))
        .await
        .expect_err("the self-signed hop is checked");
    let listed = read(&port, whole(from, listing(&["127.0.0.1"]))).await;

    assert_eq!(unlisted.kind, JobErrorKind::Tls, "{}", unlisted.message);
    assert_eq!(listed.expect("the target's own host is listed"), BODY);
    assert_eq!(
        start.requests().len(),
        2,
        "the origin passed its check both times"
    );
    let requests = target.requests();
    assert_eq!(requests.len(), 1, "only the listed hop reached the target");
    assert_eq!(carried(&requests[0]), Vec::<&str>::new(), "another origin");
    assert!(
        start
            .requests()
            .iter()
            .all(|request| carried(request) == SECRET_HEADERS)
    );
}

#[tokio::test(start_paused = true)]
async fn secrets_stay_on_a_redirect_within_a_listed_origin() {
    let server = FaultServer::start_self_signed().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    server.redirect(START, Redirect::new(307, PATH));
    let port = HttpProtocol::new(Arc::new(PausedClock::default())).expect("client builds");

    let body = read(&port, whole(server.url(START), listing(&["127.0.0.1"]))).await;

    assert_eq!(body.expect("the listed host downloads"), BODY);
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(|request| carried(request) == SECRET_HEADERS));
}
