//! Announces to HTTP(S) trackers: the query follows the tracker's own,
//! the reply reads back, certificates are checked, and a tracker on this
//! computer is never contacted. The test server listens on loopback and
//! the fake network reaches it as a public address.

use std::sync::Arc;

use bw_core::ports::TrackerPort;
use bw_core::torrent::announce::TrackerErrorKind;
use bw_testkit::server::{FaultServer, Redirect, Resource};
use bytes::Bytes;
use url::Url;

use crate::support::network::{FakeNetwork, PUBLIC};
use crate::support::trackers::{on, started, trusting};

pub const REPLY: &[u8] = b"d8:completei4e8:intervali1800e5:peers6:\x08\x08\x04\x04\x1a\xe1e";

pub async fn tracker(body: &'static [u8]) -> FaultServer {
    let server = FaultServer::start().await;
    server.serve("/announce", Resource::new(Bytes::from_static(body)));
    server
}

/// A network on which `localhost` is a public tracker.
pub fn public() -> Arc<FakeNetwork> {
    let network = FakeNetwork::new();
    network.name("localhost", &[PUBLIC]);
    network
}

/// `path` on `server`, named `localhost`.
pub fn named(server: &FaultServer, path: &str) -> Url {
    let mut url = server.url(path);
    url.set_host(Some("localhost")).expect("host");
    url
}

#[tokio::test]
async fn an_announce_reads_the_reply_and_keeps_the_passkey() {
    let server = tracker(REPLY).await;
    let mut url = named(&server, "/announce");
    url.set_query(Some("passkey=k3y"));
    let network = public();

    let reply = on(&network).0.announce(&url, &started()).await.expect("reply");

    assert_eq!(reply.seeders, Some(4));
    assert_eq!(reply.peers, ["8.8.4.4:6881".parse().expect("peer")]);
    let requests = server.requests();
    let query = requests[0].query.as_deref().expect("query");
    assert!(query.starts_with("passkey=k3y&info_hash=%AB%AB"), "{query}");
    assert!(query.ends_with("&event=started"), "{query}");
    assert_eq!(requests[0].header("accept-encoding"), Some("identity"));
    assert_eq!(network.lookups(), ["localhost"]);
}

#[tokio::test]
async fn a_redirect_is_followed() {
    let server = tracker(REPLY).await;
    server.redirect("/old", Redirect::new(302, "/announce"));

    let reply = on(&public())
        .0
        .announce(&named(&server, "/old"), &started())
        .await;

    assert_eq!(reply.expect("reply").interval.as_secs(), 1800);
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn a_failure_reason_is_a_refusal() {
    let server = tracker(b"d14:failure reason12:unregisterede").await;

    let error = on(&public())
        .0
        .announce(&named(&server, "/announce"), &started())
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
    let url = named(&server, "/announce");
    let network = public();

    let refused = trusting(&network, Vec::new()).0.announce(&url, &started()).await;
    let root = server.root_certificate().expect("root");
    let trusted = trusting(&network, vec![root]).0.announce(&url, &started()).await;

    assert_eq!(
        refused.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Unreachable)
    );
    assert_eq!(trusted.map(|reply| reply.seeders), Ok(Some(4)));
}

#[tokio::test]
async fn a_tracker_on_this_computer_is_not_contacted() {
    let server = tracker(REPLY).await;
    let network = FakeNetwork::new();
    network.name(
        "localhost",
        &[
            "127.0.0.1".parse().expect("address"),
            "::1".parse().expect("address"),
        ],
    );
    let (client, _clock) = on(&network);

    for url in [server.url("/announce"), named(&server, "/announce")] {
        let error = client.announce(&url, &started()).await;
        assert_eq!(
            error.map(drop).map_err(|error| error.kind),
            Err(TrackerErrorKind::NotPublic),
            "{url}"
        );
    }
    assert!(server.requests().is_empty());
    assert!(network.connects().is_empty());
}

#[tokio::test]
async fn only_tracker_schemes_are_announced_to() {
    let url = Url::parse("wss://tracker.example/announce").expect("url");

    let error = on(&public()).0.announce(&url, &started()).await;

    assert_eq!(
        error.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Unsupported)
    );
}
