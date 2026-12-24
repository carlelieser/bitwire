//! What a tracker may ask of the engine is bounded: announce intervals,
//! how many peers are asked for and read, and the URL data a UDP
//! announce carries (BEP 41).

use std::time::Duration;

use bw_core::torrent::announce::{Announce, AnnounceEvent, MAX_PEERS_PER_REPLY, TrackerErrorKind, http, udp};
use url::Url;

/// A tracker can neither make the engine announce in a loop nor silence
/// it for good: intervals are held from five minutes to a day.
#[test]
fn intervals_are_held_within_bounds() {
    let cases = [
        (0, 300),
        (60, 300),
        (300, 300),
        (1800, 1800),
        (3600, 3600),
        (7200, 7200),
        (86_400, 86_400),
        (100_000, 86_400),
    ];
    for (sent, kept) in cases {
        let body = format!("d8:intervali{sent}e12:min intervali{sent}ee");
        let reply = http::read_reply(body.as_bytes()).expect("reply");
        let expected = Duration::from_secs(kept);
        assert_eq!(
            (reply.interval, reply.min_interval),
            (expected, Some(expected)),
            "{sent}"
        );
        let mut datagram = b"\x00\x00\x00\x01\x00\x00\x00\x07".to_vec();
        datagram.extend_from_slice(&u32::try_from(sent).expect("small").to_be_bytes());
        datagram.extend_from_slice(&[0; 8]);
        let reply = udp::read_announce(&datagram, 7, false).expect("udp reply");
        assert_eq!(reply.interval, expected, "udp {sent}");
    }
    let huge = http::read_reply(b"d8:intervali99999999999999ee").expect("reply");
    assert_eq!(huge.interval, Duration::from_secs(86_400));
}

/// A tracker that says never to come back sooner than its `min interval`
/// is announced to no sooner than that, once both are held.
#[test]
fn the_interval_is_never_shorter_than_the_min_interval() {
    let cases = [
        (600, 1200, 1200),
        (600, 7200, 7200),
        (600, 100_000, 86_400),
        (1800, 600, 1800),
    ];
    for (interval, min, kept) in cases {
        let body = format!("d8:intervali{interval}e12:min intervali{min}ee");
        let reply = http::read_reply(body.as_bytes()).expect("reply");
        assert_eq!(reply.interval, Duration::from_secs(kept), "{interval} {min}");
        assert!(reply.min_interval <= Some(reply.interval), "{reply:?}");
    }
}

#[test]
fn no_more_peers_are_asked_for_than_are_read() {
    let mut greedy = announce();
    greedy.wanted = 5000;
    let tracker = Url::parse("http://tracker.example/announce").expect("url");
    let query = http::announce_url(&tracker, &greedy)
        .query()
        .expect("query")
        .to_owned();
    assert!(query.contains("&numwant=200&"), "{query}");
    let datagram = udp::announce_request(1, 2, &greedy);
    assert_eq!(&datagram[92..96], &200_i32.to_be_bytes());
    assert_eq!(MAX_PEERS_PER_REPLY, 200);
}

#[test]
fn a_datagram_longer_than_any_answer_is_refused() {
    assert_eq!(udp::MAX_DATAGRAM_BYTES, 20 + 200 * 18);
    let mut datagram = b"\x00\x00\x00\x01\x00\x00\x00\x07\x00\x00\x07\x08\0\0\0\0\0\0\0\0".to_vec();
    datagram.resize(udp::MAX_DATAGRAM_BYTES, 0);
    assert!(
        udp::read_announce(&datagram, 7, true).is_ok(),
        "the largest answer is read"
    );
    datagram.push(0);
    let error = udp::read_announce(&datagram, 7, true).expect_err("refused");
    assert_eq!(error.kind, TrackerErrorKind::Malformed);
}

#[test]
fn a_udp_announce_carries_the_trackers_path_and_query() {
    let tracker = Url::parse("udp://tracker.example:6969/announce?passkey=s3cr3t").expect("url");
    let mut expected = vec![0x2, 24];
    expected.extend_from_slice(b"/announce?passkey=s3cr3t");
    expected.push(0x0);
    assert_eq!(udp::url_data(&tracker), expected);
    assert!(udp::url_data(&Url::parse("udp://tracker.example:6969").expect("url")).is_empty());
    assert!(udp::url_data(&Url::parse("udp://tracker.example:6969/").expect("url")).is_empty());

    let long = format!("udp://tracker.example:6969/{}", "a".repeat(299));
    let options = udp::url_data(&Url::parse(&long).expect("url"));
    assert_eq!((options[0], options[1]), (0x2, 255));
    assert_eq!((options[257], options[258]), (0x2, 45));
    assert_eq!(options.len(), 2 + 255 + 2 + 45 + 1);
    assert_eq!(options.last(), Some(&0x0));
}

fn announce() -> Announce {
    Announce {
        info_hash: [1; 20],
        peer_id: *b"-BW0001-abcdefghijkl",
        port: 6881,
        uploaded: 0,
        downloaded: 0,
        left: 0,
        event: AnnounceEvent::Regular,
        wanted: 50,
        key: 1,
        tracker_id: None,
    }
}
