//! The rules a tracker's reply meets that come from elsewhere: peers are
//! judged by the one table of special-purpose addresses and the blocked
//! ports, and a tracker's text by the one rule for shown text.

use std::net::{IpAddr, SocketAddr};

use bw_core::special_addresses::is_globally_reachable;
use bw_core::torrent::announce::{TrackerErrorKind, http, is_peer_address};

fn peer(text: &str) -> SocketAddr {
    text.parse().expect("peer")
}

#[test]
fn peers_are_judged_by_the_special_purpose_table() {
    let refused = [
        "[3fff::1]:6881",
        "[2001:2::1]:6881",
        "[fec0::1]:6881",
        "[::a00:1]:6881",
        "[64:ff9b::a00:1]:6881",
        "198.51.100.7:6881",
    ];
    for text in refused {
        assert!(!is_peer_address(&peer(text)), "{text} is not usable");
    }
    assert!(
        is_peer_address(&peer("[64:ff9b::808:808]:6881")),
        "a NAT64 form of a public address is judged as that address"
    );
    for address in ["8.8.8.8", "2606:4700::1111", "100.63.255.255", "2001:4860::1"] {
        let ip: IpAddr = address.parse().expect("address");
        let usable = is_peer_address(&SocketAddr::new(ip, 6881));
        assert_eq!(usable, is_globally_reachable(ip), "{address}");
    }
}

#[test]
fn peers_on_a_blocked_port_are_dropped() {
    for text in [
        "8.8.8.8:6667",
        "8.8.8.8:5060",
        "[2606:4700::1111]:10080",
        "8.8.8.8:2049",
    ] {
        assert!(!is_peer_address(&peer(text)), "{text} is not usable");
    }
    for text in ["8.8.8.8:6670", "8.8.8.8:6881"] {
        assert!(is_peer_address(&peer(text)), "{text} is usable");
    }
}

#[test]
fn a_failure_reason_follows_the_one_text_rule() {
    let reason = "Banned \u{1f469}\u{200d}\u{1f4bb} client\u{200b}x\u{202e}";
    let body = format!("d14:failure reason{}:{reason}e", reason.len());

    let error = http::read_reply(body.as_bytes()).expect_err("refused");

    assert_eq!(error.kind, TrackerErrorKind::Refused);
    assert_eq!(error.message, "Banned \u{1f469}\u{200d}\u{1f4bb} clientx");
}
