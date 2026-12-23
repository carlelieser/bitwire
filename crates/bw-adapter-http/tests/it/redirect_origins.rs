//! What a request carries across a redirect: the cookie and the extra
//! headers go only to the origin the context binds them to, whatever URL
//! the request starts at (ARCHITECTURE §12.3).

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::ProtocolPort;
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, Secret, SourceRef};
use bw_runtime::TokioClock;
use bw_testkit::server::{FaultServer, Recorded, Redirect, Resource};
use bytes::Bytes;
use url::Url;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const PATH: &str = "/files/alphabet.txt";
const SECRET_HEADERS: [&str; 3] = ["cookie", "authorization", "x-api-key"];

async fn serving() -> FaultServer {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    server
}

fn context() -> RequestContext {
    RequestContext {
        cookies: Some(Secret::new("session=abc")),
        headers: vec![
            ("Authorization".to_owned(), Secret::new("Bearer token")),
            ("X-Api-Key".to_owned(), Secret::new("key")),
        ],
        ..RequestContext::default()
    }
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

/// Downloads `start` with secrets bound to `bound`.
async fn download_bound(start: Url, bound: Option<url::Origin>) -> Vec<u8> {
    let context = RequestContext {
        origin: bound,
        ..context()
    };
    let request = RangeRequest {
        source: source(start),
        context,
        options: RequestOptions::default(),
        range: 0..BODY.len() as u64,
        validator: None,
    };
    let mut stream = http().open(request).await.expect("the download opens");
    let mut body = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.expect("the body reads") {
        body.extend_from_slice(&chunk);
    }
    body
}

async fn download(start: Url) -> Vec<u8> {
    let bound = Some(start.origin());
    download_bound(start, bound).await
}

fn carried(request: &Recorded) -> Vec<&'static str> {
    SECRET_HEADERS
        .into_iter()
        .filter(|name| request.header(name).is_some())
        .collect()
}

#[tokio::test]
async fn secrets_are_not_sent_to_another_origin_after_a_redirect() {
    let origin = serving().await;
    let elsewhere = serving().await;
    origin.redirect("/go", Redirect::new(302, elsewhere.url(PATH).as_str()));

    let body = download(origin.url("/go")).await;

    assert_eq!(body, BODY, "the redirect was followed");
    assert_eq!(carried(&origin.requests()[0]), SECRET_HEADERS);
    assert_eq!(carried(&elsewhere.requests()[0]), Vec::<&str>::new());
}

#[tokio::test]
async fn secrets_stay_on_a_redirect_within_the_origin() {
    let origin = serving().await;
    origin.redirect("/go", Redirect::new(307, PATH));

    let body = download(origin.url("/go")).await;

    assert_eq!(body, BODY);
    let requests = origin.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(|request| carried(request) == SECRET_HEADERS));
}

#[tokio::test]
async fn secrets_return_when_a_redirect_comes_back_to_the_origin() {
    let origin = serving().await;
    let elsewhere = FaultServer::start().await;
    origin.redirect("/go", Redirect::new(302, elsewhere.url("/via").as_str()));
    elsewhere.redirect("/via", Redirect::new(302, origin.url(PATH).as_str()));

    let body = download(origin.url("/go")).await;

    assert_eq!(body, BODY);
    assert_eq!(carried(&elsewhere.requests()[0]), Vec::<&str>::new());
    let requests = origin.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(|request| carried(request) == SECRET_HEADERS));
}

#[tokio::test]
async fn a_probe_keeps_secrets_from_another_origin_too() {
    let origin = serving().await;
    let elsewhere = serving().await;
    origin.redirect("/go", Redirect::new(301, elsewhere.url(PATH).as_str()));
    let bound = RequestContext {
        origin: Some(origin.url("/").origin()),
        ..context()
    };

    let probe = http()
        .probe(&source(origin.url("/go")), &bound, RequestOptions::default())
        .await
        .expect("the probe follows the redirect");

    assert_eq!(probe.size, Some(BODY.len() as u64));
    assert_eq!(carried(&origin.requests()[0]), SECRET_HEADERS);
    assert_eq!(carried(&elsewhere.requests()[0]), Vec::<&str>::new());
}

#[tokio::test]
async fn secrets_bound_to_another_origin_are_not_sent_to_the_link_itself() {
    let given_for = serving().await;
    let link = serving().await;

    let body = download_bound(link.url(PATH), Some(given_for.url("/").origin())).await;

    assert_eq!(body, BODY);
    assert_eq!(carried(&link.requests()[0]), Vec::<&str>::new());
    assert!(given_for.requests().is_empty());
}

#[tokio::test]
async fn secrets_bound_to_no_origin_are_sent_nowhere() {
    let link = serving().await;

    let body = download_bound(link.url(PATH), None).await;

    assert_eq!(body, BODY);
    assert_eq!(carried(&link.requests()[0]), Vec::<&str>::new());
}
