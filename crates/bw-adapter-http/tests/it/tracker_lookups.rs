//! How a tracker's host becomes the addresses it is reached at: only the
//! public ones of a name are connected to, a literal address is checked
//! without a lookup, a lookup that never ends frees its announce at the
//! announce's deadline, and an announce cancelled while queued for a
//! lookup takes no place with it. Each test steps the announce one poll at
//! a time, so code that waits where it should answer fails at once.

use std::net::SocketAddr;
use std::task::Poll;
use std::time::Duration;

use bw_core::ports::TrackerPort;
use bw_core::torrent::announce::TrackerErrorKind;
use url::Url;

use crate::http_trackers::{REPLY, named, tracker};
use crate::support::network::{FakeNetwork, PUBLIC};
use crate::support::trackers::{on, started, step};
use crate::support::udp_tracker::UdpTracker;

#[tokio::test]
async fn only_the_public_addresses_of_a_name_are_connected_to() {
    let server = tracker(REPLY).await;
    let network = FakeNetwork::new();
    let private = "192.168.1.1".parse().expect("address");
    network.name("localhost", &[private, PUBLIC]);
    let url = named(&server, "/announce");

    let reply = on(&network).0.announce(&url, &started()).await;

    assert_eq!(reply.map(|reply| reply.seeders), Ok(Some(4)));
    let port = url.port().expect("port");
    assert_eq!(network.connects(), [SocketAddr::new(PUBLIC, port)]);
}

/// A `udp` URL's host is never parsed as an address, so a literal one
/// reaches the guard as a name would and is checked there.
#[test]
fn a_literal_udp_address_is_checked_and_reached_without_a_lookup() {
    let network = FakeNetwork::new();
    network.serve_udp(UdpTracker::new(SocketAddr::new(PUBLIC, 6969), Vec::new()));
    let (client, _clock) = on(&network);
    let announce = started();

    for (host, expected) in [
        ("93.184.215.14", Ok(())),
        ("10.0.0.1", Err(TrackerErrorKind::NotPublic)),
        ("[::ffff:10.0.0.1]", Err(TrackerErrorKind::NotPublic)),
    ] {
        let url = Url::parse(&format!("udp://{host}:6969/announce")).expect("url");
        let Poll::Ready(announced) = step(Box::pin(client.announce(&url, &announce)).as_mut()) else {
            panic!("{host} waited")
        };
        assert_eq!(
            announced.map(drop).map_err(|error| error.kind),
            expected,
            "{host}"
        );
    }
    assert!(network.lookups().is_empty(), "an address is not looked up");
    assert_eq!(network.binds(), [SocketAddr::new(PUBLIC, 6969)]);
}

/// A lookup that never returns ends its announce at the announce's own
/// deadline; its place among the lookups stays taken until the lookup ends.
#[tokio::test]
async fn a_lookup_that_never_returns_ends_its_announce_at_the_deadline() {
    let server = tracker(REPLY).await;
    let network = FakeNetwork::new();
    network.hold("localhost");
    let (client, clock) = on(&network);
    let (url, announce) = (named(&server, "/announce"), started());
    let mut announcing = Box::pin(client.announce(&url, &announce));

    assert!(step(announcing.as_mut()).is_pending());
    assert_eq!(network.lookups(), ["localhost"]);
    clock.advance(Duration::from_secs(30));

    let Poll::Ready(error) = step(announcing.as_mut()) else {
        panic!("past its deadline")
    };
    let error = error.expect_err("timed out");
    assert_eq!(
        (error.kind, error.message.as_str()),
        (TrackerErrorKind::Unreachable, "the tracker sent nothing in time")
    );
    assert!(server.requests().is_empty());
}

/// Four lookups hold every place and a fifth announce waits for one; it is
/// cancelled there, and once the four lookups end, four places are free
/// again and no more.
#[test]
fn an_announce_cancelled_in_the_lookup_queue_takes_no_place() {
    let network = FakeNetwork::new();
    let names: Vec<String> = (0..10).map(|n| format!("slow{n}.test")).collect();
    names.iter().for_each(|name| network.hold(name));
    let (client, _clock) = on(&network);
    let announce = started();
    let urls: Vec<Url> = names
        .iter()
        .map(|name| Url::parse(&format!("udp://{name}:6969")).expect("url"))
        .collect();
    let mut first: Vec<_> = urls[..5]
        .iter()
        .map(|url| Box::pin(client.announce(url, &announce)))
        .collect();
    first
        .iter_mut()
        .for_each(|announcing| assert!(step(announcing.as_mut()).is_pending()));
    assert_eq!(network.lookups(), names[..4], "the fifth waits for a place");

    drop(first.pop());
    drop(first);
    network.release();
    let mut second: Vec<_> = urls[5..]
        .iter()
        .map(|url| Box::pin(client.announce(url, &announce)))
        .collect();
    second
        .iter_mut()
        .for_each(|announcing| assert!(step(announcing.as_mut()).is_pending()));

    assert_eq!(network.lookups()[4..], names[5..9], "four places, as before");
}
