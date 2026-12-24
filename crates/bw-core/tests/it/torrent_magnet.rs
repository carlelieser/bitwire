//! Magnet links: each hash form reads, conflicting or broken hashes are
//! refused, and every list in a link is cleaned and bounded.

use bw_core::torrent::{Magnet, MagnetErrorKind, TorrentVersion, limits};

const HEX: &str = "c12fe1c06bba254a9dc9f519b335aa7c1367a88a";
const BASE32: &str = "YEX6DQDLXISUVHOJ6UM3GNNKPQJWPKEK";
const V2: &str = "1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e";

fn magnet(query: &str) -> Result<Magnet, MagnetErrorKind> {
    Magnet::parse(&format!("magnet:?{query}"))
}

#[test]
fn reads_a_v1_hash_in_hex_or_base32_alike() {
    let hex = magnet(&format!("xt=urn:btih:{HEX}")).expect("hex");
    let base32 = magnet(&format!("xt=urn:btih:{}", BASE32.to_lowercase())).expect("base32");
    assert_eq!(hex.info_hashes, base32.info_hashes);
    assert_eq!(hex.info_hashes.v1_hex().as_deref(), Some(HEX));
    assert_eq!(hex.info_hashes.version(), TorrentVersion::V1);
}

#[test]
fn a_hybrid_link_names_both_hashes() {
    let link = magnet(&format!("xt=urn:btih:{HEX}&xt=urn:btmh:{V2}")).expect("hybrid");
    assert_eq!(link.info_hashes.version(), TorrentVersion::Hybrid);
    assert_eq!(link.info_hashes.v2_hex().as_deref(), Some(&V2[4..]));
    assert_eq!(link.info_hashes.primary_hex(), &V2[4..]);
}

#[test]
fn refuses_links_that_name_no_torrent_or_two() {
    assert_eq!(
        magnet("dn=x").expect_err("none"),
        MagnetErrorKind::MissingInfoHash
    );
    assert_eq!(
        magnet("xt=urn:btih:abc").expect_err("short"),
        MagnetErrorKind::InvalidInfoHash
    );
    assert_eq!(
        magnet("xt=urn:btmh:1114abcd").expect_err("not sha256"),
        MagnetErrorKind::InvalidInfoHash
    );
    let two = format!("xt=urn:btih:{HEX}&xt.2=urn:btih:{}", "0".repeat(40));
    assert_eq!(
        magnet(&two).expect_err("two"),
        MagnetErrorKind::ConflictingInfoHashes
    );
    let same = format!("xt=urn:btih:{HEX}&xt.2=urn:btih:{BASE32}");
    assert!(magnet(&same).is_ok(), "one torrent named twice");
    assert_eq!(
        Magnet::parse("https://x/").expect_err("scheme"),
        MagnetErrorKind::NotAMagnet
    );
    let long = format!("magnet:?xt=urn:btih:{HEX}&dn={}", "a".repeat(64 * 1024));
    assert_eq!(Magnet::parse(&long).expect_err("long"), MagnetErrorKind::TooLong);
}

#[test]
fn the_display_name_is_cleaned_as_a_file_name_is() {
    let link = magnet(&format!("xt=urn:btih:{HEX}&dn=..%2F..%2Fevil%E2%80%AE.exe")).expect("parses");
    assert_eq!(link.display_name.as_deref(), Some(".._.._evil.exe"));
    for nothing in ["..", "...", "%E2%80%AE", "%E2%80%8B"] {
        let link = magnet(&format!("xt=urn:btih:{HEX}&dn={nothing}")).expect("parses");
        assert_eq!(link.display_name, None, "{nothing:?}");
    }
}

#[test]
fn keeps_only_usable_trackers_seeds_and_literal_peers() {
    let query = format!(
        "xt=urn:btih:{HEX}&tr=udp%3A%2F%2Ft.example%3A80&tr.1=javascript%3Aalert(1)&tr.2=udp%3A%2F%2Ft.example%3A80\
         &ws=https%3A%2F%2Fseed.example%2Ff&ws=file%3A%2F%2F%2Fetc%2Fpasswd\
         &x.pe=10.0.0.1%3A6881&x.pe=%5B%3A%3A1%5D%3A6881&x.pe=peer.example%3A6881"
    );
    let link = magnet(&query).expect("parses");
    assert_eq!(link.trackers.tiers(), [vec!["udp://t.example:80".to_owned()]]);
    assert_eq!(link.web_seeds, ["https://seed.example/f"]);
    let peers: Vec<String> = link.peers.iter().map(ToString::to_string).collect();
    assert_eq!(peers, ["10.0.0.1:6881", "[::1]:6881"]);
}

/// The ranges a link's `so` selects.
fn selected(query: &str) -> Option<Vec<std::ops::RangeInclusive<u32>>> {
    let link = magnet(&format!("xt=urn:btih:{HEX}&{query}")).expect("parses");
    link.selected_files.map(|files| files.ranges().to_vec())
}

#[test]
fn select_only_reads_indices_and_ranges_within_bounds() {
    assert_eq!(selected("so=4-6,0,2,5"), Some(vec![0..=0, 2..=2, 4..=6]));
    assert_eq!(selected("so=0-3,2-5,6,9"), Some(vec![0..=6, 9..=9]));
    assert_eq!(selected("so=0-500000"), None);
    assert_eq!(selected("so=3-1"), None);
}

#[test]
fn only_the_first_select_is_read() {
    assert_eq!(selected("so=1&so=2"), Some(vec![1..=1]));
    assert_eq!(selected("so=x&so=2"), None);
}

#[test]
fn a_select_holds_at_most_its_bound_of_ranges_whatever_it_covers() {
    let parts = |count: u32| {
        (0..count)
            .map(|part| format!("{}", part * 2))
            .collect::<Vec<_>>()
            .join(",")
    };
    let bound = u32::try_from(limits::MAX_SELECTED_RANGES).expect("small");
    assert_eq!(
        selected(&format!("so={}", parts(bound))).map(|ranges| ranges.len()),
        Some(limits::MAX_SELECTED_RANGES)
    );
    assert_eq!(selected(&format!("so={}", parts(bound + 1))), None);
    let whole = "&so=0-499999".repeat(5_000);
    assert_eq!(selected(&whole[1..]), Some(vec![0..=499_999]));
}

#[test]
fn many_trackers_and_peers_stop_at_their_bounds() {
    let trackers: String = (0..300)
        .map(|index| format!("&tr=udp%3A%2F%2Ft{index}.example%3A1"))
        .collect();
    let peers: String = (0..100)
        .map(|index| format!("&x.pe=10.0.0.{}%3A{}", index % 250, 1000 + index))
        .collect();
    let link = magnet(&format!("xt=urn:btih:{HEX}{trackers}{peers}")).expect("parses");
    assert_eq!(link.trackers.tiers().iter().map(Vec::len).sum::<usize>(), 256);
    assert_eq!(link.peers.len(), 64);
}

#[test]
fn debug_output_names_urls_by_origin_and_only_counts_peers() {
    let query = format!(
        "xt=urn:btih:{HEX}&tr=https%3A%2F%2Ft.example%2Fannounce%3Fpasskey%3Dsecret\
         &ws=https%3A%2F%2Fseed.example%2Fprivate%2Ftoken&x.pe=10.9.8.7:6881"
    );
    let shown = format!("{:?}", magnet(&query).expect("parses"));
    assert!(
        shown.contains("https://t.example") && shown.contains("https://seed.example"),
        "{shown}"
    );
    for hidden in ["passkey", "secret", "private", "token", "10.9.8.7"] {
        assert!(!shown.contains(hidden), "{hidden} in {shown}");
    }
    assert!(shown.contains("peers: 1"), "{shown}");
}

/// The peer rule (blocked ports, ports below 1024, local addresses) is
/// applied where peers are used, so a link keeps every literal peer.
#[test]
fn literal_peers_are_kept_as_given() {
    let query = format!("xt=urn:btih:{HEX}&x.pe=127.0.0.1%3A1&x.pe=192.168.1.2%3A6667&x.pe=10.0.0.1%3A0");
    let link = magnet(&query).expect("parses");
    let peers: Vec<String> = link.peers.iter().map(ToString::to_string).collect();
    assert_eq!(peers, ["127.0.0.1:1", "192.168.1.2:6667", "10.0.0.1:0"]);
}
