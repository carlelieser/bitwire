//! Announces to UDP trackers (BEP 15) over an in-memory network and a
//! manual clock: connect then announce, a lost datagram is sent again
//! after its wait, an error is the tracker's refusal, and a tracker on
//! this computer is never contacted. Each test steps the announce one poll
//! at a time, so code that waits where it should answer fails at once.

use std::net::SocketAddr;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use bw_core::ports::TrackerPort;
use bw_core::torrent::announce::{TrackerErrorKind, udp};
use bw_testkit::fakes::ManualClock;
use url::Url;

use crate::support::network::{FakeNetwork, PUBLIC};
use crate::support::trackers::{on, started, step};
use crate::support::udp_tracker::{Answer, CONNECTION, PEER, UdpTracker};

const URL: &str = "udp://tracker.test:6969/announce?passkey=k3y";

fn serving(script: Vec<Answer>) -> (Arc<FakeNetwork>, Arc<UdpTracker>) {
    let network = FakeNetwork::new();
    network.name("tracker.test", &[PUBLIC]);
    let tracker = UdpTracker::new(SocketAddr::new(PUBLIC, 6969), script);
    network.serve_udp(tracker.clone());
    (network, tracker)
}

/// How long each pending sleep waits, shortest first.
fn waits(clock: &ManualClock) -> Vec<Duration> {
    let mut waits: Vec<Duration> = clock
        .sleepers()
        .iter()
        .map(|sleep| sleep.due - sleep.started)
        .collect();
    waits.sort();
    waits
}

fn url() -> Url {
    Url::parse(URL).expect("url")
}

#[test]
fn an_announce_connects_then_reads_the_reply() {
    let (network, tracker) = serving(Vec::new());
    let (client, _clock) = on(&network);

    let (url, announce) = (url(), started());
    let Poll::Ready(reply) = step(Box::pin(client.announce(&url, &announce)).as_mut()) else {
        panic!("the announce waited with its answers in hand");
    };

    let reply = reply.expect("reply");
    assert_eq!(reply.interval, Duration::from_secs(1800));
    assert_eq!((reply.leechers, reply.seeders), (Some(2), Some(3)));
    assert_eq!(reply.peers, [PEER.parse::<SocketAddr>().expect("peer")]);
    let received = tracker.received();
    assert_eq!(received.len(), 2);
    assert_eq!(
        &received[1][..8],
        &CONNECTION,
        "the announce uses the connection id"
    );
    assert_eq!(&received[1][16..36], &[0xab; 20]);
    assert_eq!(&received[1][80..84], &2_u32.to_be_bytes(), "started");
    assert_eq!(&received[1][98..], &udp::url_data(&url), "BEP 41 URL data");
}

#[test]
fn a_lost_datagram_is_sent_again_after_its_wait() {
    let (network, tracker) = serving(vec![Answer::Ignore]);
    let (client, clock) = on(&network);
    let (url, announce) = (url(), started());
    let mut announcing = Box::pin(client.announce(&url, &announce));

    assert!(step(announcing.as_mut()).is_pending());
    assert_eq!(waits(&clock), [Duration::from_secs(15), Duration::from_secs(225)]);
    clock.advance(Duration::from_secs(15));

    assert!(matches!(step(announcing.as_mut()), Poll::Ready(Ok(_))));
    assert_eq!(tracker.received().len(), 3, "connect, connect again, announce");
}

#[test]
fn an_error_is_the_trackers_refusal() {
    let (network, _tracker) = serving(vec![Answer::Reply, Answer::Error]);
    let (client, _clock) = on(&network);

    let Poll::Ready(Err(error)) = step(Box::pin(client.announce(&url(), &started())).as_mut()) else {
        panic!("not refused at once");
    };

    assert_eq!(
        (error.kind, error.message.as_str()),
        (TrackerErrorKind::Refused, "torrent not registered")
    );
}

#[test]
fn a_tracker_on_this_computer_or_its_network_is_not_contacted() {
    let network = FakeNetwork::new();
    network.name("localhost", &["127.0.0.1".parse().expect("address")]);
    network.name("router.test", &["192.168.1.1".parse().expect("address")]);
    let (client, _clock) = on(&network);

    for host in ["127.0.0.1", "[::1]", "10.0.0.1", "localhost", "router.test"] {
        let url = Url::parse(&format!("udp://{host}:6969")).expect("url");
        let announced = step(Box::pin(client.announce(&url, &started())).as_mut());
        let Poll::Ready(error) = announced else {
            panic!("{host} waited")
        };
        assert_eq!(
            error.map(drop).map_err(|error| error.kind),
            Err(TrackerErrorKind::NotPublic),
            "{host}"
        );
    }
    assert!(network.binds().is_empty(), "nothing was sent");
}

#[test]
fn a_tracker_url_with_a_user_name_is_not_announced_to() {
    let (network, _tracker) = serving(Vec::new());
    let (client, _clock) = on(&network);
    let url = Url::parse("udp://user:secret@tracker.test:6969/announce").expect("url");

    let announced = step(Box::pin(client.announce(&url, &started())).as_mut());

    let Poll::Ready(error) = announced else {
        panic!("waited")
    };
    assert_eq!(
        error.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Unsupported)
    );
    assert!(network.lookups().is_empty());
}

#[test]
fn a_connection_id_is_kept_for_its_minute() {
    let (network, tracker) = serving(Vec::new());
    let (client, clock) = on(&network);
    let announce = || step(Box::pin(client.announce(&url(), &started())).as_mut()).is_ready();

    assert!(announce());
    clock.advance(Duration::from_secs(59));
    assert!(announce());
    assert_eq!(tracker.received().len(), 3, "connect, announce, announce");
    clock.advance(Duration::from_secs(1));
    assert!(announce());

    let actions: Vec<u8> = tracker.received().iter().map(|datagram| datagram[11]).collect();
    assert_eq!(
        actions,
        [0, 1, 1, 0, 1],
        "a minute on, the tracker is connected to again"
    );
}

#[test]
fn datagrams_from_elsewhere_or_for_another_request_are_passed_over() {
    for stray in [Answer::Foreign, Answer::OtherTransaction] {
        let (network, _tracker) = serving(vec![Answer::Reply, stray]);
        let (client, _clock) = on(&network);

        let announced = step(Box::pin(client.announce(&url(), &started())).as_mut());

        let Poll::Ready(reply) = announced else {
            panic!("{stray:?}: waited")
        };
        let peers = reply.expect("the tracker's own reply").peers;
        assert_eq!(peers, [PEER.parse::<SocketAddr>().expect("peer")], "{stray:?}");
    }
}

#[test]
fn a_datagram_longer_than_any_reply_is_refused() {
    let (network, _tracker) = serving(vec![Answer::Reply, Answer::Oversized]);
    let (client, _clock) = on(&network);

    let announced = step(Box::pin(client.announce(&url(), &started())).as_mut());

    let Poll::Ready(error) = announced else {
        panic!("waited")
    };
    assert_eq!(
        error.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Malformed)
    );
}

#[test]
fn one_deadline_holds_the_whole_announce_lookup_included() {
    let (network, _tracker) = serving(Vec::new());
    network.hold("tracker.test");
    let (client, clock) = on(&network);
    let (url, announce) = (url(), started());
    let mut announcing = Box::pin(client.announce(&url, &announce));

    assert!(step(announcing.as_mut()).is_pending());
    assert_eq!(waits(&clock), [Duration::from_secs(225)]);
    clock.advance(Duration::from_secs(225));

    let Poll::Ready(error) = step(announcing.as_mut()) else {
        panic!("past its deadline")
    };
    assert_eq!(
        error.map(drop).map_err(|error| error.kind),
        Err(TrackerErrorKind::Unreachable)
    );
}

#[test]
fn name_lookups_run_four_at_a_time() {
    let network = FakeNetwork::new();
    let names: Vec<String> = (0..5).map(|n| format!("slow{n}.test")).collect();
    for name in &names {
        network.hold(name);
    }
    let (client, clock) = on(&network);
    let announce = started();
    let urls: Vec<Url> = names
        .iter()
        .map(|name| Url::parse(&format!("udp://{name}:6969")).expect("url"))
        .collect();
    let mut announcing: Vec<_> = urls
        .iter()
        .map(|url| Box::pin(client.announce(url, &announce)))
        .collect();

    for announce in &mut announcing {
        assert!(step(announce.as_mut()).is_pending());
    }

    assert_eq!(network.lookups(), names[..4]);
    assert_eq!(clock.sleepers().len(), 5, "every announce is under way");
    drop(announcing.remove(0));
    assert!(step(announcing[3].as_mut()).is_pending());
    assert_eq!(
        network.lookups().len(),
        4,
        "a lookup that has not ended keeps its place"
    );
}
