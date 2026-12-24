//! Rules a tracker URL meets before anything is sent: no port of another
//! service (the Fetch standard's blocked ports), no address the one table
//! of special-purpose addresses refuses, and the name Bitwire gives
//! itself.

use std::net::IpAddr;
use std::task::Poll;

use bw_core::client::client_version;
use bw_core::net::BLOCKED_PORTS;
use bw_core::ports::TrackerPort;
use bw_core::torrent::announce::TrackerErrorKind;
use url::Url;

use crate::http_trackers::{REPLY, named, public, tracker};
use crate::support::network::FakeNetwork;
use crate::support::trackers::{on, started, step};

fn refusal(client: &bw_adapter_http::TrackerClient, url: &str) -> (TrackerErrorKind, String) {
    let url = Url::parse(url).expect("url");
    let announce = started();
    let Poll::Ready(Err(error)) = step(Box::pin(client.announce(&url, &announce)).as_mut()) else {
        panic!("{url} was not refused at once");
    };
    (error.kind, error.message)
}

#[test]
fn a_tracker_on_a_blocked_port_is_refused_before_any_lookup() {
    let network = FakeNetwork::new();
    let (client, _clock) = on(&network);
    let cases = [
        ("http://tracker.test:25/announce", 25),
        ("https://tracker.test:6667/announce", 6667),
        ("udp://tracker.test:5060", 5060),
        ("http://8.8.8.8:2049/announce", 2049),
    ];

    for (url, port) in cases {
        let expected = format!("port {port} is used by another service");
        assert_eq!(
            refusal(&client, url),
            (TrackerErrorKind::Unsupported, expected),
            "{url}"
        );
    }

    assert!(network.lookups().is_empty(), "nothing was looked up");
    assert!(network.binds().is_empty(), "nothing was sent");
}

#[test]
fn every_blocked_port_is_refused_on_every_scheme() {
    let network = FakeNetwork::new();
    let (client, _clock) = on(&network);

    for port in BLOCKED_PORTS {
        for scheme in ["http", "https", "udp"] {
            let url = format!("{scheme}://tracker.test:{port}/announce");
            let expected = format!("port {port} is used by another service");
            assert_eq!(
                refusal(&client, &url),
                (TrackerErrorKind::Unsupported, expected),
                "{url}"
            );
        }
    }

    assert!(network.lookups().is_empty(), "nothing was looked up");
    assert!(network.binds().is_empty(), "nothing was sent");
}

#[test]
fn a_tracker_the_special_address_table_refuses_is_not_contacted() {
    let network = FakeNetwork::new();
    let benchmarking: IpAddr = "2001:2::5".parse().expect("address");
    network.name("bench.test", &[benchmarking]);
    let (client, _clock) = on(&network);

    for url in [
        "udp://[3fff::1]:6969",
        "udp://[2001:2::1]:6969",
        "udp://bench.test:6969",
    ] {
        assert_eq!(refusal(&client, url).0, TrackerErrorKind::NotPublic, "{url}");
    }

    assert!(network.binds().is_empty(), "nothing was sent");
}

#[tokio::test]
async fn an_announce_names_bitwire_and_asks_for_compact_peers() {
    let server = tracker(REPLY).await;
    let network = public();

    on(&network)
        .0
        .announce(&named(&server, "/announce"), &started())
        .await
        .expect("reply");

    let requests = server.requests();
    let agent = format!("Bitwire/{}", client_version());
    assert_eq!(requests[0].header("user-agent"), Some(agent.as_str()));
    let query = requests[0].query.as_deref().expect("query");
    assert!(query.contains("&compact=1&"), "{query}");
}
