//! What a request carries as `Referer`, and what goes from `https` to
//! `http`: the referrer follows a browser's default policy,
//! `strict-origin-when-cross-origin` (ARCHITECTURE §7.2), and secrets never
//! leave their origin, so a downgrade to the same host carries neither.

use std::sync::Arc;

use bw_adapter_http::HttpProtocol;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::ProtocolPort;
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, Secret, SourceRef};
use bw_core::request_rules::referrer;
use bw_testkit::fakes::PausedClock;
use bw_testkit::server::{FaultServer, Recorded, Redirect, Resource};
use bytes::Bytes;
use url::Url;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const START: &str = "/start";
const PATH: &str = "/files/alphabet.txt";

fn whole(url: Url, page: &Url) -> RangeRequest {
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
            referrer: Some(referrer(page.as_str()).expect("a referrer")),
            origin,
            ..RequestContext::default()
        },
        options: RequestOptions::default(),
        range: 0..BODY.len() as u64,
        validator: None,
    }
}

async fn download(port: &HttpProtocol, request: RangeRequest) -> Vec<u8> {
    let mut stream = port.open(request).await.expect("the download opens");
    let mut body = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.expect("the body reads") {
        body.extend_from_slice(&chunk);
    }
    body
}

fn sent(request: &Recorded) -> [Option<&str>; 3] {
    ["referer", "cookie", "authorization"].map(|name| request.header(name))
}

#[tokio::test(start_paused = true)]
async fn the_whole_referrer_goes_to_its_own_origin_and_only_the_origin_elsewhere() {
    let origin = FaultServer::start().await;
    let elsewhere = FaultServer::start().await;
    elsewhere.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    origin.redirect(START, Redirect::new(302, elsewhere.url(PATH).as_str()));
    let page = origin.url("/page?q=1");
    let port = HttpProtocol::new(Arc::new(PausedClock::default())).expect("client builds");

    let body = download(&port, whole(origin.url(START), &page)).await;

    assert_eq!(body, BODY);
    assert_eq!(origin.requests()[0].header("referer"), Some(page.as_str()));
    let page_origin = format!("{}/", page.origin().ascii_serialization());
    assert_eq!(
        sent(&elsewhere.requests()[0]),
        [Some(page_origin.as_str()), None, None]
    );
}

#[tokio::test(start_paused = true)]
async fn a_redirect_from_https_to_http_on_the_same_host_carries_no_referrer_or_secrets() {
    let secure = FaultServer::start_tls().await;
    let plain = FaultServer::start().await;
    plain.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    let downgrade = plain.url(PATH);
    assert_eq!(downgrade.host(), secure.url(START).host(), "the same host");
    secure.redirect(START, Redirect::new(302, downgrade.as_str()));
    let page = secure.url("/page");
    let roots = secure.root_certificate().into_iter().collect();
    let port = HttpProtocol::trusting(roots, Arc::new(PausedClock::default())).expect("client builds");

    let body = download(&port, whole(secure.url(START), &page)).await;

    assert_eq!(body, BODY);
    assert_eq!(
        sent(&secure.requests()[0]),
        [Some(page.as_str()), Some("session=abc"), Some("Bearer token")]
    );
    assert_eq!(sent(&plain.requests()[0]), [None, None, None]);
}
