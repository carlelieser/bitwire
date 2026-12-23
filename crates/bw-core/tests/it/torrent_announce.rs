//! Announces: the HTTP query keeps the tracker's own, replies are read
//! within bounds and their peers filtered, UDP datagrams follow BEP 15,
//! and peers are filtered.

use std::net::SocketAddr;
use std::time::Duration;

use bw_core::torrent::InfoHashes;
use bw_core::torrent::announce::{
    Announce, AnnounceEvent, MAX_PEERS_PER_REPLY, MAX_REPLY_BYTES, TrackerErrorKind, http, is_peer_address,
    keep_peers, udp,
};
use url::Url;

fn announce(event: AnnounceEvent) -> Announce {
    Announce {
        info_hash: *b"\x01\x02 abc~-._%&=+\xff\x00\x10xy!",
        peer_id: *b"-BW0001-abcdefghijkl",
        port: 6881,
        uploaded: 10,
        downloaded: 20,
        left: 30,
        event,
        wanted: 50,
        key: 0xdead_beef,
        tracker_id: None,
    }
}

#[test]
fn the_query_follows_the_trackers_own() {
    let tracker = Url::parse("https://tracker.example/a/announce?passkey=s3cr3t#part").expect("url");
    let url = http::announce_url(&tracker, &announce(AnnounceEvent::Started));
    assert_eq!(
        url.as_str(),
        "https://tracker.example/a/announce?passkey=s3cr3t\
         &info_hash=%01%02%20abc~-._%25%26%3D%2B%FF%00%10xy%21\
         &peer_id=-BW0001-abcdefghijkl&port=6881&uploaded=10&downloaded=20&left=30\
         &compact=1&no_peer_id=1&numwant=50&key=deadbeef&event=started"
    );
}

#[test]
fn a_regular_announce_sends_no_event_and_returns_the_tracker_id() {
    let tracker = Url::parse("http://tracker.example/announce").expect("url");
    let mut regular = announce(AnnounceEvent::Regular);
    regular.tracker_id = Some("id 7".to_owned());
    let url = http::announce_url(&tracker, &regular);
    let query = url.query().expect("query");
    assert!(!query.contains("event="), "{query}");
    assert!(query.ends_with("&key=deadbeef&trackerid=id%207"), "{query}");
    assert!(query.starts_with("info_hash="), "{query}");
}

#[test]
fn a_reply_reads_its_peers_in_every_form() {
    let mut body = b"d8:completei5e10:incompletei7e8:intervali1800e12:min intervali60e".to_vec();
    // 93.184.215.14:6881 compact, then an IPv6 peer.
    body.extend_from_slice(b"5:peers6:\x5d\xb8\xd7\x0e\x1a\xe1");
    body.extend_from_slice(b"6:peers618:\x20\x01\x0d\xb9\0\0\0\0\0\0\0\0\0\0\0\x01\x1a\xe2");
    body.extend_from_slice(b"10:tracker id3:abce");
    let reply = http::read_reply(&body).expect("reply");
    assert_eq!(reply.interval, Duration::from_secs(1800));
    assert_eq!(reply.min_interval, Some(Duration::from_secs(300)));
    assert_eq!((reply.seeders, reply.leechers), (Some(5), Some(7)));
    assert_eq!(reply.tracker_id.as_deref(), Some("abc"));
    let peers: Vec<String> = reply.peers.iter().map(ToString::to_string).collect();
    assert_eq!(peers, ["93.184.215.14:6881", "[2001:db9::1]:6882"]);

    let listed = b"d8:intervali900e5:peersld2:ip12:151.101.1.694:porti6889eed2:ip12:151.101.1.694:porti6889eed2:ip9:localhost4:porti1eeee";
    let reply = http::read_reply(listed).expect("listed reply");
    assert_eq!(
        reply.peers,
        ["151.101.1.69:6889".parse::<SocketAddr>().expect("addr")]
    );
}

#[test]
fn peers_are_bounded_and_unusable_ones_dropped() {
    let mut compact = Vec::new();
    // Port 0, loopback, broadcast, private, then more peers than are kept.
    compact.extend_from_slice(b"\x08\x08\x08\x08\x00\x00\x7f\x00\x00\x01\x1a\xe1\xff\xff\xff\xff\x1a\xe1");
    compact.extend_from_slice(b"\x0a\x00\x00\x01\x1a\xe1");
    for n in 0..300_u16 {
        let [high, low] = n.to_be_bytes();
        compact.extend_from_slice(&[31, 0, high, low, 0x1a, 0xe1]);
    }
    let mut body = format!("d8:intervali60e5:peers{}:", compact.len()).into_bytes();
    body.extend_from_slice(&compact);
    body.push(b'e');
    let reply = http::read_reply(&body).expect("reply");
    assert_eq!(reply.peers.len(), MAX_PEERS_PER_REPLY);
    assert_eq!(
        reply.peers[0],
        "31.0.0.0:6881".parse::<SocketAddr>().expect("addr")
    );
}

#[test]
fn a_failure_reason_is_a_refusal_in_clean_text() {
    let reason = format!("Unregistered\u{202e} torrent\x07 {}", "x".repeat(500));
    let body = format!("d14:failure reason{}:{reason}e", reason.len());
    let error = http::read_reply(body.as_bytes()).expect_err("refused");
    assert_eq!(error.kind, TrackerErrorKind::Refused);
    assert!(
        error.message.starts_with("Unregistered torrent x"),
        "{}",
        error.message
    );
    assert_eq!(error.message.chars().count(), 200);
}

#[test]
fn a_reply_that_is_not_one_is_malformed() {
    let too_large = vec![b'0'; MAX_REPLY_BYTES + 1];
    let cases: [&[u8]; 5] = [
        b"d5:peers0:e",
        b"d8:intervali-1ee",
        b"li1ee",
        b"<html>busy</html>",
        &too_large,
    ];
    for body in cases {
        let error = http::read_reply(body).expect_err("malformed");
        assert_eq!(
            error.kind,
            TrackerErrorKind::Malformed,
            "{:?}",
            String::from_utf8_lossy(body)
        );
    }
    let odd_id = http::read_reply(b"d8:intervali60e10:tracker id3:a\x01be").expect("reply");
    assert_eq!(
        odd_id.tracker_id, None,
        "an id that is not plain text is not sent back"
    );
}

#[test]
fn udp_datagrams_follow_bep_15() {
    assert_eq!(
        udp::connect_request(0x0102_0304),
        *b"\x00\x00\x04\x17\x27\x10\x19\x80\x00\x00\x00\x00\x01\x02\x03\x04"
    );
    let reply = b"\x00\x00\x00\x00\x01\x02\x03\x04\x11\x22\x33\x44\x55\x66\x77\x88";
    assert_eq!(udp::read_connect(reply, 0x0102_0304), Ok(0x1122_3344_5566_7788));
    let other = udp::read_connect(reply, 9).expect_err("another transaction");
    assert_eq!(other.kind, TrackerErrorKind::Malformed);

    let datagram = udp::announce_request(0x1122_3344_5566_7788, 7, &announce(AnnounceEvent::Stopped));
    assert_eq!(
        &datagram[..16],
        b"\x11\x22\x33\x44\x55\x66\x77\x88\x00\x00\x00\x01\x00\x00\x00\x07"
    );
    assert_eq!(&datagram[16..36], &announce(AnnounceEvent::Stopped).info_hash);
    assert_eq!(&datagram[56..64], &20_u64.to_be_bytes(), "downloaded");
    assert_eq!(&datagram[64..72], &30_u64.to_be_bytes(), "left");
    assert_eq!(&datagram[72..80], &10_u64.to_be_bytes(), "uploaded");
    assert_eq!(&datagram[80..84], &3_u32.to_be_bytes(), "stopped");
    assert_eq!(&datagram[88..98], b"\xde\xad\xbe\xef\x00\x00\x00\x32\x1a\xe1");
}

#[test]
fn a_udp_reply_reads_peers_by_the_trackers_family() {
    let head = b"\x00\x00\x00\x01\x00\x00\x00\x07\x00\x00\x07\x08\x00\x00\x00\x02\x00\x00\x00\x03";
    let mut v4 = head.to_vec();
    v4.extend_from_slice(b"\x5d\xb8\xd7\x0e\x1a\xe1");
    let reply = udp::read_announce(&v4, 7, false).expect("reply");
    assert_eq!(reply.interval, Duration::from_secs(1800));
    assert_eq!((reply.leechers, reply.seeders), (Some(2), Some(3)));
    assert_eq!(
        reply.peers,
        ["93.184.215.14:6881".parse::<SocketAddr>().expect("addr")]
    );
    let six = udp::read_announce(&v4, 7, true).expect("too short for one IPv6 peer");
    assert!(six.peers.is_empty());

    let error = udp::read_announce(b"\x00\x00\x00\x03\x00\x00\x00\x07banned\x1b[0m", 7, false);
    let error = error.expect_err("refused");
    assert_eq!(
        (error.kind, error.message.as_str()),
        (TrackerErrorKind::Refused, "banned[0m")
    );
    assert_eq!(udp::timeout(0), Duration::from_secs(15));
    assert_eq!(udp::timeout(3), Duration::from_secs(120));
}

/// No LAN tracker is reached, so no source a torrent names may aim the
/// engine at this computer, its network, or a service's port.
#[test]
fn peers_are_public_hosts_on_unprivileged_ports() {
    let usable = ["8.8.8.8:1024", "[2606:4700::1111]:51413", "[::ffff:1.1.1.1]:6881"];
    let unusable = [
        "127.0.0.1:6881",
        "[::1]:6881",
        "0.0.0.0:6881",
        "10.0.0.1:6881",
        "172.16.0.9:6881",
        "192.168.1.9:6881",
        "169.254.1.1:6881",
        "100.64.0.1:6881",
        "[fe80::1]:6881",
        "[fd00::1]:6881",
        "224.0.0.1:6881",
        "[::ffff:127.0.0.1]:6881",
        "8.8.8.8:0",
        "8.8.8.8:1023",
        "8.8.8.8:22",
    ];
    for peer in usable {
        assert!(is_peer_address(&peer.parse().expect("peer")), "{peer} is usable");
    }
    for peer in unusable {
        assert!(
            !is_peer_address(&peer.parse().expect("peer")),
            "{peer} is not usable"
        );
    }
    let kept =
        keep_peers(["10.0.0.1:6881", "8.8.8.8:6881", "8.8.8.8:6881"].map(|peer| peer.parse().expect("peer")));
    assert_eq!(kept, ["8.8.8.8:6881".parse::<SocketAddr>().expect("peer")]);
}

#[test]
fn a_hybrid_torrent_announces_both_hashes() {
    let v2: [u8; 32] = std::array::from_fn(|n| u8::try_from(n).expect("small"));
    let hashes = InfoHashes::new(Some([9; 20]), Some(v2)).expect("hashes");
    let truncated: [u8; 20] = std::array::from_fn(|n| u8::try_from(n).expect("small"));
    assert_eq!(hashes.announce_hashes(), [[9; 20], truncated]);
    let v2_only = InfoHashes::new(None, Some(v2)).expect("hashes");
    assert_eq!(v2_only.announce_hashes(), [truncated]);
}

/// A tracker can neither make the engine announce in a loop nor silence
/// it for good: intervals are held from five minutes to an hour.
#[test]
fn intervals_are_held_within_bounds() {
    let cases = [
        (0, 300),
        (60, 300),
        (300, 300),
        (1800, 1800),
        (3600, 3600),
        (86_400, 3600),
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
    assert_eq!(huge.interval, Duration::from_secs(3600));
}
