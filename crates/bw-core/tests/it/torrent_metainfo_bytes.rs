//! What a torrent keeps of itself: the info dictionary's bytes, its piece
//! hashes and layers, and its private flag, whether read from a file or
//! fetched from peers, whose bytes are checked against the hashes named
//! before they are read.

use bw_core::torrent::{InfoHashes, Metainfo, MetainfoErrorKind};
use bw_testkit::torrent::{Bencode, TorrentBuilder, Version};
use sha2::{Digest as _, Sha256};

fn bytes(length: usize, seed: u8) -> Vec<u8> {
    (0..length)
        .map(|index| (index as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn two_files(version: Version) -> TorrentBuilder {
    TorrentBuilder::new("album", version)
        .file(&["a.flac"], bytes(40_000, 1))
        .file(&["covers", "b.jpg"], bytes(5_000, 2))
}

fn info_of(builder: &TorrentBuilder) -> Vec<u8> {
    let mut root = builder.root();
    root.entry("info").expect("info").encode()
}

#[test]
fn an_info_dictionary_from_peers_keeps_its_private_flag() {
    let info = info_of(&two_files(Version::V1).private());
    assert!(Metainfo::from_stored_info(&info).expect("parses").is_private());
    let public = info_of(&two_files(Version::V1));
    assert!(!Metainfo::from_stored_info(&public).expect("parses").is_private());
}

#[test]
fn fetched_metadata_is_hashed_before_it_is_read() {
    let builder = two_files(Version::Hybrid);
    let info = info_of(&builder);
    let hybrid = Metainfo::parse(&builder.build()).expect("parses").info_hashes();
    let fetched = Metainfo::from_fetched_info(&info, &hybrid).expect("the named torrent");
    assert_eq!(fetched.info_hashes(), hybrid);
    let by_v1 = InfoHashes::new(hybrid.v1(), None).expect("v1");
    let joined = Metainfo::from_fetched_info(&info, &by_v1).expect("a v1 link to a hybrid");
    assert_eq!(joined.info_hashes(), hybrid, "the hybrid's hashes, both");
    let mut wrong = info.clone();
    wrong[info.len() - 2] ^= 1;
    for bytes in [wrong, b"not bencode at all".to_vec()] {
        let refused = Metainfo::from_fetched_info(&bytes, &hybrid).expect_err("refused");
        assert_eq!(refused.kind, MetainfoErrorKind::InfoHashMismatch);
    }
}

#[test]
fn v1_metadata_is_refused_for_a_link_that_names_a_hybrid() {
    let v1_info = info_of(&two_files(Version::V1));
    let v1 = Metainfo::from_stored_info(&v1_info)
        .expect("parses")
        .info_hashes();
    let sha256: [u8; 32] = Sha256::digest(&v1_info).into();
    let named = InfoHashes::new(v1.v1(), Some(sha256)).expect("both");
    let refused = Metainfo::from_fetched_info(&v1_info, &named).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::InfoHashMismatch);
}

#[test]
fn a_torrent_keeps_what_a_swarm_needs_to_rebuild_it() {
    let builder = TorrentBuilder::new("album", Version::Hybrid)
        .file(&["a.flac"], bytes(40_000, 1))
        .file(&["b.jpg"], bytes(5_000, 2));
    let torrent = Metainfo::parse(&builder.build()).expect("parses");
    let info = info_of(&builder);
    assert_eq!(torrent.info_bytes().as_ref(), info.as_slice());
    let hashes = torrent.v1_piece_hashes().expect("v1 pieces");
    assert_eq!(hashes.len() as u64, 20 * torrent.piece_count());
    let mut root = builder.root();
    let Some(Bencode::Dict(layers)) = root.entry("piece layers") else {
        panic!("piece layers");
    };
    let Some(Bencode::Bytes(layer)) = layers.values().next() else {
        panic!("one layer");
    };
    assert_eq!(
        torrent.piece_layer(0).map(|layer| layer.to_vec()),
        Some(layer.clone())
    );
    assert_eq!(torrent.piece_layer(2), None, "a file of one piece has none");
    let v2 = Metainfo::parse(&two_files(Version::V2).build()).expect("parses");
    assert_eq!(v2.v1_piece_hashes(), None);
}

#[test]
fn debug_output_names_trackers_by_origin_and_never_dumps_the_torrent() {
    let builder = two_files(Version::V1).tracker("https://tracker.example/abc123passkey/announce");
    let (torrent, sources) = Metainfo::parse_with_sources(&builder.build()).expect("parses");
    let shown = format!("{torrent:?} {sources:?}");
    assert!(shown.contains("https://tracker.example"), "{shown}");
    assert!(!shown.contains("passkey"), "{shown}");
    assert!(shown.len() < 1_000, "{shown}");
}
