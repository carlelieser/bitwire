//! Following redirects: statuses, `Location` forms, the hop limit, naming
//! from the final URL, and ranges across a redirect.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bw_runtime::TokioClock;
use bw_testkit::server::{Fault, FaultServer, Redirect, Resource};
use bytes::Bytes;
use url::Url;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const PATH: &str = "/files/alphabet.txt";
/// The adapter follows this many redirects and fails on the next one.
const MAX_HOPS: usize = 10;

async fn serving() -> FaultServer {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    server
}

fn source(url: Url) -> SourceRef {
    SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::Url(url),
        state: None,
    }
}

fn http() -> HttpProtocol {
    HttpProtocol::new(Arc::new(TokioClock)).expect("client builds")
}

fn ranged(start: Url, range: std::ops::Range<u64>, validator: Option<Validator>) -> RangeRequest {
    RangeRequest {
        source: source(start),
        context: RequestContext::default(),
        options: RequestOptions::default(),
        range,
        validator,
    }
}

async fn read(request: RangeRequest) -> Result<Vec<u8>, AdapterFailure> {
    let failed = |error: ProtocolError| match error {
        ProtocolError::Failed(failure) => failure,
        ProtocolError::NeedsInput(_) => panic!("http never asks for input"),
    };
    let mut stream = http().open(request).await.map_err(failed)?;
    let mut body = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.map_err(failed)? {
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Redirects `/hop0` to `/hop1` and so on, `hops` times, ending at `PATH`.
fn chain(server: &FaultServer, hops: usize) {
    for hop in 0..hops {
        let next = if hop + 1 == hops {
            PATH.to_owned()
        } else {
            format!("/hop{}", hop + 1)
        };
        server.redirect(&format!("/hop{hop}"), Redirect::new(302, next));
    }
}

#[tokio::test]
async fn every_redirect_status_is_followed() {
    let server = serving().await;
    for status in [301, 302, 303, 307, 308] {
        server.redirect("/go", Redirect::new(status, PATH));

        let body = read(ranged(server.url("/go"), 0..36, None)).await;

        assert_eq!(body.expect("the redirect is followed"), BODY, "{status}");
    }
}

#[tokio::test]
async fn relative_and_absolute_locations_resolve_against_the_request() {
    let server = serving().await;
    let absolute_url = server.url(PATH);
    for location in [
        "/files/alphabet.txt",
        "../files/alphabet.txt",
        absolute_url.as_str(),
    ] {
        server.redirect("/a/go", Redirect::new(302, location));

        let body = read(ranged(server.url("/a/go"), 0..36, None)).await;

        assert_eq!(body.expect("the location resolves"), BODY, "{location}");
    }
}

#[tokio::test]
async fn the_final_url_names_the_file() {
    let server = serving().await;
    server.redirect("/download", Redirect::new(302, PATH));

    let probe = http()
        .probe(
            &source(server.url("/download")),
            &RequestContext::default(),
            RequestOptions::default(),
        )
        .await
        .expect("the probe follows the redirect");

    assert_eq!(probe.suggested_name.as_deref(), Some("alphabet.txt"));
    assert!(probe.has_ranges);
    assert_eq!(probe.redirected_to, Some(Locator::Url(server.url(PATH))));
}

#[tokio::test]
async fn a_probe_that_was_not_redirected_says_so() {
    let server = serving().await;

    let probe = http()
        .probe(
            &source(server.url(PATH)),
            &RequestContext::default(),
            RequestOptions::default(),
        )
        .await
        .expect("probe");

    assert_eq!(probe.redirected_to, None);
}

#[tokio::test]
async fn a_redirect_loop_fails_after_ten_hops() {
    let server = serving().await;
    server.redirect("/a", Redirect::new(302, "/b"));
    server.redirect("/b", Redirect::new(302, "/a"));

    let failure = read(ranged(server.url("/a"), 0..36, None))
        .await
        .expect_err("a loop never ends");

    assert_eq!(
        (failure.kind, failure.retry),
        (JobErrorKind::HttpStatus, Retry::Fatal)
    );
    assert!(
        failure.message.contains("redirected more than ten times"),
        "{}",
        failure.message
    );
    assert_eq!(server.requests().len(), MAX_HOPS + 1);
}

#[tokio::test]
async fn the_hop_limit_allows_ten_redirects_and_refuses_eleven() {
    let server = serving().await;
    chain(&server, MAX_HOPS);
    let allowed = read(ranged(server.url("/hop0"), 0..36, None)).await;
    chain(&server, MAX_HOPS + 1);

    let refused = read(ranged(server.url("/hop0"), 0..36, None)).await;

    assert_eq!(allowed.expect("ten redirects are followed"), BODY);
    let failure = refused.expect_err("eleven redirects are one too many");
    assert_eq!(failure.kind, JobErrorKind::HttpStatus);
}

#[tokio::test]
async fn a_range_with_its_validator_is_sent_to_every_hop() {
    let server = serving().await;
    let elsewhere = serving().await;
    server.redirect("/go", Redirect::new(307, elsewhere.url("/via").as_str()));
    elsewhere.redirect("/via", Redirect::new(308, PATH));
    let validator = Some(Validator::StrongEtag("\"v1\"".to_owned()));

    let body = read(ranged(server.url("/go"), 10..20, validator)).await;

    assert_eq!(body.expect("the range resumes"), &BODY[10..20]);
    let hops = [server.requests(), elsewhere.requests()].concat();
    assert_eq!(hops.len(), 3);
    for hop in hops {
        assert_eq!(hop.range.as_deref(), Some("bytes=10-19"), "{}", hop.path);
        assert_eq!(hop.if_range.as_deref(), Some("\"v1\""), "{}", hop.path);
    }
}

#[tokio::test]
async fn a_changed_file_behind_a_redirect_is_still_a_remote_change() {
    let server = serving().await;
    server.redirect("/go", Redirect::new(302, PATH));
    server.inject(PATH, Fault::ChangeEtag("\"v2\"".to_owned()));
    let validator = Some(Validator::StrongEtag("\"v1\"".to_owned()));

    let failure = read(ranged(server.url("/go"), 10..20, validator))
        .await
        .expect_err("the stored validator no longer matches");

    assert_eq!(failure.kind, JobErrorKind::RemoteChanged);
}

#[tokio::test]
async fn a_redirect_to_a_host_no_name_can_be_fails_without_a_lookup() {
    let server = serving().await;
    // Five labels of 63 bytes: within each label's bound, past a name's 253.
    let host = vec!["a".repeat(63); 5].join(".");
    server.redirect("/away", Redirect::new(302, format!("http://{host}/file.bin")));

    let failure = read(ranged(server.url("/away"), 0..36, None))
        .await
        .expect_err("the redirect is refused");

    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(
        failure.detail,
        Some(bw_core::ports::FailureDetail::UnresolvedHost)
    );
    assert_eq!(failure.retry, Retry::Fatal);
    assert!(!failure.message.contains(&host[..63]), "{}", failure.message);
}

#[tokio::test]
async fn a_redirect_to_an_unspecified_address_fails_before_connecting() {
    let server = serving().await;
    let closed = tokio::net::TcpListener::bind("[::1]:0").await.expect("bind");
    let port = closed.local_addr().expect("address").port();
    drop(closed);
    server.redirect("/go", Redirect::new(302, format!("http://[::]:{port}{PATH}")));

    let failure = read(ranged(server.url("/go"), 0..36, None))
        .await
        .expect_err("the redirect is refused");

    assert_eq!(failure.kind, JobErrorKind::Network);
    assert_eq!(failure.retry, Retry::Fatal);
    assert!(
        failure.message.contains("is an unspecified address"),
        "{}",
        failure.message
    );
}
