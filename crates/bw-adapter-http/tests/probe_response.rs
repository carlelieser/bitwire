//! The status and redacted headers a probe keeps (ARCHITECTURE §5): those
//! of the answer it ended on, whether a plain `206`, the `416` of an empty
//! resource, or the last hop of a redirect; and, for a probe that fails, the
//! response that failed it.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{ProtocolError, ProtocolPort};
use bw_core::request::{RequestContext, RequestOptions, SourceRef};
use bw_core::response::ProbeResponse;
use bw_runtime::TokioClock;
use bw_testkit::server::{Fault, FaultServer, Redirect, Resource, Scheme, SignIn};
use bytes::Bytes;
use std::time::Duration;

const PATH: &str = "/files/alphabet.txt";
const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

fn source(server: &FaultServer, path: &str) -> SourceRef {
    SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::Url(server.url(path)),
        state: None,
    }
}

async fn probed(server: &FaultServer, path: &str) -> ProbeResponse {
    let http = HttpProtocol::new(Arc::new(TokioClock)).expect("client builds");
    let probe = http
        .probe(
            &source(server, path),
            &RequestContext::default(),
            RequestOptions::default(),
        )
        .await
        .expect("probe");
    probe.response.expect("the response")
}

fn value<'a>(response: &'a ProbeResponse, name: &str) -> Option<&'a str> {
    let header = response.headers.iter().find(|header| header.name == name)?;
    header.value.as_deref()
}

#[tokio::test]
async fn a_probe_keeps_the_status_and_headers_it_was_answered_with() {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));

    let response = probed(&server, PATH).await;

    assert_eq!(response.status, 206);
    assert_eq!(value(&response, "etag"), Some("\"v1\""));
}

#[tokio::test]
async fn an_empty_resource_keeps_the_416_that_said_so() {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::new()));

    let response = probed(&server, PATH).await;

    assert_eq!(response.status, 416);
    assert_eq!(value(&response, "content-range"), Some("bytes */0"));
}

#[tokio::test]
async fn a_redirect_keeps_the_response_of_its_last_hop() {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    server.redirect("/old/link", Redirect::new(302, PATH));

    let response = probed(&server, "/old/link").await;

    assert_eq!(response.status, 206);
    assert_eq!(value(&response, "etag"), Some("\"v1\""));
    assert!(
        response.headers.iter().all(|header| header.name != "location"),
        "the redirect's own headers are not the answer's: {response:?}"
    );
}

/// The response a failed probe carries.
async fn failed_with(server: &FaultServer, path: &str) -> ProbeResponse {
    let http = HttpProtocol::new(Arc::new(TokioClock)).expect("client builds");
    let failed = http
        .probe(
            &source(server, path),
            &RequestContext::default(),
            RequestOptions::default(),
        )
        .await
        .expect_err("the probe fails");
    let ProtocolError::Failed(failure) = failed else {
        panic!("not a failure: {failed:?}");
    };
    *failure.response.expect("the response that failed it")
}

#[tokio::test]
async fn a_missing_file_carries_its_404() {
    let server = FaultServer::start().await;

    let response = failed_with(&server, "/files/missing.bin").await;

    assert_eq!(response.status, 404);
}

#[tokio::test]
async fn a_busy_server_carries_its_429_and_retry_after() {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    let retry_after = Duration::from_secs(7);
    server.inject(PATH, Fault::TooManyRequests { retry_after });

    let response = failed_with(&server, PATH).await;

    assert_eq!(response.status, 429);
    assert_eq!(value(&response, "retry-after"), Some("7"));
}

#[tokio::test]
async fn a_sign_in_request_carries_its_401_without_the_challenge() {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    server.protect(PATH, SignIn::new(&[Scheme::Basic], "ann", "pa55"));

    let response = failed_with(&server, PATH).await;

    assert_eq!(response.status, 401);
    let challenge = response
        .headers
        .iter()
        .find(|header| header.name == "www-authenticate");
    assert_eq!(challenge.expect("named").value, None);
}

#[tokio::test]
async fn a_redirect_to_another_site_names_only_its_origin() {
    let origin = FaultServer::start().await;
    let other = FaultServer::start().await;
    other.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    let mut target = other.url(PATH);
    target.set_query(Some("sig=s3cret"));
    let _ = target.set_username("ann");
    origin.redirect("/old/link", Redirect::new(302, target.as_str()));

    let response = probed(&origin, "/old/link").await;

    let site = other.url("/").origin().ascii_serialization();
    assert_eq!(response.answered_by.as_deref(), Some(site.as_str()));
    let shown = format!("{response:?}");
    for secret in ["s3cret", "ann", PATH] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
}

#[tokio::test]
async fn a_redirect_within_the_site_names_no_other_site() {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    server.redirect("/old/link", Redirect::new(302, PATH));

    let response = probed(&server, "/old/link").await;

    assert_eq!(response.answered_by, None);
}
