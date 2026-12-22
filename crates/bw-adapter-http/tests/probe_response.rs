//! The status and redacted headers a probe keeps (ARCHITECTURE §5): those
//! of the answer it ended on, whether a plain `206`, the `416` of an empty
//! resource, or the last hop of a redirect.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::ProtocolPort;
use bw_core::request::{RequestContext, RequestOptions, SourceRef};
use bw_core::response::ProbeResponse;
use bw_runtime::TokioClock;
use bw_testkit::server::{FaultServer, Redirect, Resource};
use bytes::Bytes;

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
