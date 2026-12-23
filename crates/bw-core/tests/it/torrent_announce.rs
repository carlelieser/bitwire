//! Announces: the HTTP query keeps the tracker's own, replies are read
//! within bounds and their peers filtered, UDP datagrams follow BEP 15,
//! and a torrent reaches only public trackers.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use bw_core::text::untrusted;
use bw_core::torrent::InfoHashes;
use bw_core::torrent::announce::{
    Announce, AnnounceEvent, MAX_PEERS_PER_REPLY, MAX_REPLY_BYTES, TrackerErrorKind, http, is_peer_address,
    is_public_address, udp,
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
    // 203.0.113.7:6881 compact, then 198.51.100.2 listed and a repeat.
    body.extend_from_slice(b"5:peers6:\xcb\x00\x71\x07\x1a\xe1");
    body.extend_from_slice(b"6:peers618:\x20\x01\x0d\xb9\0\0\0\0\0\0\0\0\0\0\0\x01\x1a\xe2");
    body.extend_from_slice(b"10:tracker id3:abce");
    let reply = http::read_reply(&body).expect("reply");
    assert_eq!(reply.interval, Duration::from_secs(1800));
    assert_eq!(reply.min_interval, Some(Duration::from_secs(60)));
    assert_eq!((reply.seeders, reply.leechers), (Some(5), Some(7)));
    assert_eq!(reply.tracker_id.as_deref(), Some("abc"));
    let peers: Vec<String> = reply.peers.iter().map(ToString::to_string).collect();
    assert_eq!(peers, ["203.0.113.7:6881", "[2001:db9::1]:6882"]);

    let listed = b"d8:intervali900e5:peersld2:ip12:198.51.100.24:porti80eed2:ip12:198.51.100.24:porti80eed2:ip9:localhost4:porti1eeee";
    let reply = http::read_reply(listed).expect("listed reply");
    assert_eq!(
        reply.peers,
        ["198.51.100.2:80".parse::<SocketAddr>().expect("addr")]
    );
}

#[test]
fn peers_are_bounded_and_unusable_ones_dropped() {
    let mut compact = Vec::new();
    // Port 0, loopback, broadcast, then more peers than are kept.
    compact.extend_from_slice(b"\x08\x08\x08\x08\x00\x00\x7f\x00\x00\x01\x1a\xe1\xff\xff\xff\xff\x1a\xe1");
    for n in 0..300_u16 {
        let [high, low] = n.to_be_bytes();
        compact.extend_from_slice(&[10, 0, high, low, 0x1a, 0xe1]);
    }
    let mut body = format!("d8:intervali60e5:peers{}:", compact.len()).into_bytes();
    body.extend_from_slice(&compact);
    body.push(b'e');
    let reply = http::read_reply(&body).expect("reply");
    assert_eq!(reply.peers.len(), MAX_PEERS_PER_REPLY);
    assert_eq!(
        reply.peers[0],
        "10.0.0.0:6881".parse::<SocketAddr>().expect("addr")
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
    v4.extend_from_slice(b"\xcb\x00\x71\x07\x1a\xe1");
    let reply = udp::read_announce(&v4, 7, false).expect("reply");
    assert_eq!(reply.interval, Duration::from_secs(1800));
    assert_eq!((reply.leechers, reply.seeders), (Some(2), Some(3)));
    assert_eq!(
        reply.peers,
        ["203.0.113.7:6881".parse::<SocketAddr>().expect("addr")]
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

#[test]
fn only_public_trackers_are_reached() {
    let public = [
        "8.8.8.8",
        "203.0.114.1",
        "2606:4700::1111",
        "2002:808:808::1",
        "::ffff:1.1.1.1",
    ];
    let local = [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.1.1",
        "100.64.0.1",
        "0.0.0.0",
        "255.255.255.255",
        "224.0.0.1",
        "192.0.0.8",
        "198.18.0.1",
        "203.0.113.9",
        "240.0.0.1",
        "::1",
        "::",
        "fe80::1",
        "fd00::1",
        "ff02::1",
        "2001:db8::1",
        "::ffff:192.168.0.1",
        "2002:c0a8:101::1",
        "64:ff9b::a00:1",
    ];
    for address in public {
        assert!(is_public_address(parse(address)), "{address} is public");
    }
    for address in local {
        assert!(!is_public_address(parse(address)), "{address} is not public");
    }
}

#[test]
fn peers_may_be_on_the_network_but_not_on_this_computer() {
    let usable = [
        "192.168.1.9:6881",
        "10.0.0.1:1",
        "[fe80::1]:6881",
        "[2001:db8::1]:51413",
    ];
    let unusable = [
        "127.0.0.1:6881",
        "[::1]:6881",
        "0.0.0.0:6881",
        "8.8.8.8:0",
        "224.0.0.1:6881",
        "[::ffff:127.0.0.1]:80",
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

#[test]
fn untrusted_text_is_shown_clean_and_bounded() {
    assert_eq!(
        untrusted("  a\u{0}b\u{202e}c\u{2066}d e\u{301}  ", 10),
        "abcd \u{e9}"
    );
    assert_eq!(untrusted("abcdef", 3), "abc");
    let once = untrusted("x \u{7}  y  ", 3);
    assert_eq!(once, "x");
    assert_eq!(untrusted(&once, 3), once);
}

fn parse(address: &str) -> IpAddr {
    address.parse().expect("address")
}
