//! Info hashes: what names a torrent, read from the forms links use.

use bw_core::torrent::{InfoHashes, TorrentVersion, parse_v1, parse_v2};

const INFO: &[u8] = b"d4:name1:xe";
const SHA1_HEX: &str = "c06fadd1439dd2d619fec4538d69a54e614bb831";

#[test]
fn a_hybrid_is_named_by_both_hashes_of_its_info_dictionary() {
    let hybrid = InfoHashes::of_info(INFO, TorrentVersion::Hybrid);
    let v1 = InfoHashes::of_info(INFO, TorrentVersion::V1);
    let v2 = InfoHashes::of_info(INFO, TorrentVersion::V2);
    assert_eq!(hybrid.version(), TorrentVersion::Hybrid);
    assert_eq!((hybrid.v1(), hybrid.v2()), (v1.v1(), v2.v2()));
    assert_eq!(v1.v1_hex().as_deref(), Some(SHA1_HEX));
    assert_eq!(v1.v2(), None);
    assert_eq!(
        hybrid.primary_hex(),
        v2.v2_hex().expect("v2"),
        "v2 names a hybrid"
    );
    assert!(hybrid.is_same_torrent(&v1) && hybrid.is_same_torrent(&v2));
    assert!(hybrid.is_same_torrent(&hybrid));
    assert!(!v1.is_same_torrent(&v2), "no hash in common");
    let other = InfoHashes::of_info(b"d4:name1:ye", TorrentVersion::V1);
    assert!(!hybrid.is_same_torrent(&other));
}

#[test]
fn metadata_is_of_a_named_torrent_only_when_it_carries_every_hash_named() {
    let hybrid = InfoHashes::of_info(INFO, TorrentVersion::Hybrid);
    let v1 = InfoHashes::of_info(INFO, TorrentVersion::V1);
    let v2 = InfoHashes::of_info(INFO, TorrentVersion::V2);
    assert!(!v1.is_same_torrent(&hybrid), "v1 metadata for a hybrid link");
    assert!(!v2.is_same_torrent(&hybrid), "v2 metadata for a hybrid link");
    assert!(v1.is_same_torrent(&v1) && v2.is_same_torrent(&v2));
}

#[test]
fn reads_v1_hashes_in_hex_and_base32_and_v2_as_a_multihash() {
    let hex = parse_v1(SHA1_HEX).expect("hex");
    assert_eq!(parse_v1(&SHA1_HEX.to_uppercase()), Some(hex));
    assert_eq!(parse_v1("YBX23UKDTXJNMGP6YRJY22NFJZQUXOBR"), Some(hex));
    assert_eq!(parse_v1("ybx23ukdtxjnmgp6yrjy22nfjzquxobr"), Some(hex));
    assert_eq!(parse_v1(&SHA1_HEX[1..]), None);
    let v2 = format!("1220{}", "ab".repeat(32));
    assert_eq!(parse_v2(&v2), Some([0xab; 32]));
    assert_eq!(parse_v2(&format!("1114{}", "ab".repeat(32))), None, "not SHA-256");
    assert_eq!(InfoHashes::new(None, None), None);
}

#[test]
fn a_torrent_job_input_names_its_hashes_alone_v1_first() {
    let hybrid = InfoHashes::of_info(INFO, TorrentVersion::Hybrid);
    let v2 = InfoHashes::of_info(INFO, TorrentVersion::V2)
        .v2_hex()
        .expect("v2");

    let link = hybrid.magnet();

    assert_eq!(
        link,
        format!("magnet:?xt=urn:btih:{SHA1_HEX}&xt=urn:btmh:1220{v2}")
    );
    let only_v1 = InfoHashes::of_info(INFO, TorrentVersion::V1);
    assert_eq!(only_v1.magnet(), format!("magnet:?xt=urn:btih:{SHA1_HEX}"));
}

#[test]
fn links_that_share_a_hash_name_one_info_dictionary() {
    let hybrid = InfoHashes::of_info(INFO, TorrentVersion::Hybrid);
    let v1 = InfoHashes::of_info(INFO, TorrentVersion::V1);
    let v2 = InfoHashes::of_info(INFO, TorrentVersion::V2);
    let other = InfoHashes::of_info(b"d4:name1:ye", TorrentVersion::Hybrid);

    assert!(hybrid.shares_a_hash(&v1) && v1.shares_a_hash(&hybrid));
    assert!(hybrid.shares_a_hash(&v2) && v2.shares_a_hash(&hybrid));
    assert!(!v1.shares_a_hash(&v2), "no hash in common");
    assert!(!hybrid.shares_a_hash(&other));
}
