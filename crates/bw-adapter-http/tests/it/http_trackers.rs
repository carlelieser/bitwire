//! Announces to HTTP(S) trackers: the query follows the tracker's own,
//! the reply reads back, certificates are checked, and a tracker on this
//! computer is never contacted.

use bw_adapter_http::Reach;
use bw_core::ports::TrackerPort;
use bw_core::torrent::announce::TrackerErrorKind;
use bw_testkit::server::{FaultServer, Redirect, Resource};
use bytes::Bytes;
use url::Url;

use crate::support::trackers::{client, started, trusting};

const REPLY: &[u8] = b"d8:completei4e8:intervali1800e5:peers6:\xcb\x00\x71\x07\x1a\xe1e";

async fn tracker(body: &'static [u8]) -> FaultServer {
    let server = FaultServer::start().await;
    server.serve("/announce", Resource::new(Bytes::from_static(body)));
    server
}

#[tokio::test]
async fn an_announce_reads_the_reply_and_keeps_the_passkey() {
    let server = tracker(REPLY).await;
    let mut url = server.url("/announce");
    url.set_query(Some("passkey=k3y"));

    let reply = client(Reach::Anywhere)
        .announce(&url, &started())
        .await
        .expect("reply");

    assert_eq!(reply.seeders, Some(4));
    assert_eq!(reply.peers, ["203.0.113.7:6881".parse().expect("peer")]);
    let requests = server.requests();
    let query = requests[0].query.as_deref().expect("query");
    assert!(query.starts_with("passkey=k3y&info_hash=%AB%AB"), "{query}");
    assert!(query.ends_with("&event=started"), "{query}");
    assert_eq!(requests[0].header("accept-encoding"), Some("identity"));
}

#[tokio::test]
async fn a_redirect_is_followed() {
    let server = tracker(REPLY).await;
    server.redirect("/old", Redirect::new(302, "/announce"));

    let reply = client(Reach::Anywhere)
        .announce(&server.url("/old"), &started())
        .await;

    assert_eq!(reply.expect("reply").interval.as_secs(), 1800);
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn a_failure_reason_is_a_refusal() {
    let server = tracker(b"d14:failure reason12:unregisterede").await;

    let error = client(Reach::Anywhere)
        .announce(&server.url("/announce"), &started())
        .await;

    let error = error.expect_err("refused");
    assert_eq!(
        (error.kind, error.message.as_str()),
        (TrackerErrorKind::Refused, "unregistered")
    );
}

#[tokio::test]
async fn an_unchecked_certificate_is_never_accepted() {
    let server = FaultServer::start_tls().await;
    server.serve("/announce", Resource::new(Bytes::from_static(REPLY)));
    let url = server.url("/announce");
    let clock = std::sync::Arc::new(bw_runtime::TokioClock);

    let refused = trusting(Vec::new(), Reach::Anywhere, clock.clone())
        .announce(&url, &started())
        .await;
    let root = server.root_certificate().expect("root");
    let trusted = trusting(vec![root], Reach::Anywhere, clock)
        .announce(&url, &started())
        .await;

    assert_eq!(
        refused.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Unreachable)
    );
    assert_eq!(trusted.map(|reply| reply.seeders), Ok(Some(4)));
}

#[tokio::test]
async fn a_tracker_on_this_computer_is_not_contacted() {
    let server = tracker(REPLY).await;
    let by_address = server.url("/announce");
    let mut by_name = by_address.clone();
    by_name.set_host(Some("localhost")).expect("host");

    for url in [by_address, by_name] {
        let error = client(Reach::Public).announce(&url, &started()).await;
        assert_eq!(
            error.map(drop).map_err(|error| error.kind),
            Err(TrackerErrorKind::NotPublic),
            "{url}"
        );
    }
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn only_tracker_schemes_are_announced_to() {
    let url = Url::parse("wss://tracker.example/announce").expect("url");

    let error = client(Reach::Public).announce(&url, &started()).await;

    assert_eq!(
        error.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Unsupported)
    );
}
