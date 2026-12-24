//! What an HTTP(S) tracker cannot make an announce do: reach this
//! computer through a redirect, drop to plain HTTP, redirect for good,
//! send an endless reply, or hold the announce past 30 s on the clock.

use std::time::Duration;

use bw_core::ports::TrackerPort;
use bw_core::torrent::announce::{MAX_REPLY_BYTES, TrackerErrorKind};
use bw_testkit::server::{Fault, FaultServer, Gate, Redirect, Resource};
use bytes::Bytes;

use crate::http_trackers::{REPLY, named, public, tracker};
use crate::support::trackers::{on, started, trusting};

#[tokio::test]
async fn a_redirect_is_checked_again() {
    let server = tracker(REPLY).await;
    let port = server.url("/").port().expect("port");
    let network = public();
    network.name("router.test", &["192.168.1.1".parse().expect("address")]);
    server.redirect(
        "/to-loopback",
        Redirect::new(302, format!("http://127.0.0.1:{port}/announce")),
    );
    server.redirect(
        "/to-router",
        Redirect::new(302, format!("http://router.test:{port}/announce")),
    );
    let (client, _clock) = on(&network);

    for path in ["/to-loopback", "/to-router"] {
        let error = client.announce(&named(&server, path), &started()).await;
        assert_eq!(
            error.map(drop).map_err(|error| error.kind),
            Err(TrackerErrorKind::NotPublic),
            "{path}"
        );
    }
    let paths: Vec<String> = server
        .requests()
        .into_iter()
        .map(|request| request.path)
        .collect();
    assert_eq!(
        paths,
        ["/to-loopback", "/to-router"],
        "the redirect target is never asked"
    );
}

/// The connector would let these through: the host is public, and a
/// server stands behind it. Only the check of each hop refuses them.
#[tokio::test]
async fn a_redirect_to_another_service_or_with_a_user_name_is_not_followed() {
    let server = tracker(REPLY).await;
    let port = server.url("/").port().expect("port");
    server.redirect("/to-smtp", Redirect::new(302, "http://localhost:25/announce"));
    let signed_in = format!("http://user:pw@localhost:{port}/announce");
    server.redirect("/to-user", Redirect::new(302, signed_in));
    let network = public();
    let (client, _clock) = on(&network);
    let cases = [
        ("/to-smtp", "port 25 is used by another service"),
        ("/to-user", "a tracker URL may not hold a user name or password"),
    ];

    for (path, reason) in cases {
        let error = client.announce(&named(&server, path), &started()).await;
        let error = error.map(drop).expect_err(path);
        assert_eq!(error.kind, TrackerErrorKind::Unsupported, "{path}");
        assert_eq!(error.message, reason, "{path}");
    }

    let paths: Vec<String> = server
        .requests()
        .into_iter()
        .map(|request| request.path)
        .collect();
    assert_eq!(
        paths,
        ["/to-smtp", "/to-user"],
        "the redirect target is never asked"
    );
    let on_smtp = |address: &std::net::SocketAddr| address.port() == 25;
    assert!(
        !network.connects().iter().any(on_smtp),
        "port 25 was never dialled"
    );
}

#[tokio::test]
async fn a_redirect_from_https_to_http_is_refused() {
    let plain = tracker(REPLY).await;
    let secure = FaultServer::start_tls().await;
    let to = named(&plain, "/announce");
    secure.redirect("/announce", Redirect::new(302, to.as_str()));
    let network = public();
    let root = secure.root_certificate().expect("root");

    let error = trusting(&network, vec![root])
        .0
        .announce(&named(&secure, "/announce"), &started())
        .await;

    assert_eq!(
        error.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Unreachable)
    );
    assert_eq!(secure.requests().len(), 1);
    assert!(plain.requests().is_empty(), "nothing went out in the clear");
}

/// The chain ends at a reply, so a client that followed one redirect too
/// many would get it and fail the test rather than loop.
#[tokio::test]
async fn three_redirects_are_followed_at_most() {
    let server = tracker(REPLY).await;
    for (from, to) in [
        ("/r1", "/r2"),
        ("/r2", "/r3"),
        ("/r3", "/r4"),
        ("/r4", "/announce"),
    ] {
        server.redirect(from, Redirect::new(302, to));
    }

    let error = on(&public()).0.announce(&named(&server, "/r1"), &started()).await;

    let error = error.expect_err("too many");
    assert_eq!(
        (error.kind, error.message.as_str()),
        (
            TrackerErrorKind::Unreachable,
            "the tracker redirected too many times"
        )
    );
    assert_eq!(
        server.requests().len(),
        4,
        "the first request and three redirects"
    );
}

/// The server cuts the reply soon after the cap: a client that read past
/// the cap would see the cut, not a reply too large.
#[tokio::test]
async fn a_reply_is_read_only_up_to_its_cap() {
    let body = vec![b'x'; MAX_REPLY_BYTES + 64 * 1024];
    let server = FaultServer::start().await;
    server.serve("/announce", Resource::new(Bytes::from(body)));
    server.inject(
        "/announce",
        Fault::DropAfter(u64::try_from(MAX_REPLY_BYTES).expect("small") + 1024),
    );

    let error = on(&public())
        .0
        .announce(&named(&server, "/announce"), &started())
        .await;

    let error = error.expect_err("too large");
    assert_eq!(
        (error.kind, error.message.as_str()),
        (TrackerErrorKind::Malformed, "the reply is too large")
    );
}

#[tokio::test]
async fn an_announce_ends_after_30_seconds_on_the_clock() {
    let server = tracker(REPLY).await;
    let gate = Gate::new();
    server.inject("/announce", Fault::HeldHeaders(gate.clone()));
    let network = public();
    let (client, clock) = on(&network);
    let url = named(&server, "/announce");
    let announcing = tokio::spawn(async move { client.announce(&url, &started()).await });

    gate.held().await;
    let waits: Vec<Duration> = clock
        .sleepers()
        .iter()
        .map(|sleep| sleep.due - sleep.started)
        .collect();
    assert_eq!(waits, [Duration::from_secs(30)]);
    clock.advance(Duration::from_secs(30));

    let error = announcing.await.expect("announce").expect_err("timed out");
    assert_eq!(
        (error.kind, error.message.as_str()),
        (TrackerErrorKind::Unreachable, "the tracker sent nothing in time")
    );
    gate.open();
}

#[tokio::test]
async fn a_tracker_url_with_a_user_name_is_not_announced_to() {
    let server = tracker(REPLY).await;
    let mut url = named(&server, "/announce");
    url.set_username("user").expect("user");
    url.set_password(Some("secret")).expect("password");
    let network = public();

    let error = on(&network).0.announce(&url, &started()).await;

    assert_eq!(
        error.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Unsupported)
    );
    assert!(server.requests().is_empty());
    assert!(network.lookups().is_empty());
}
