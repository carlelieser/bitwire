//! The torrent libtorrent is given holds the info dictionary as it was
//! hashed and every v2 piece layer, and no tracker or web seed.

use bw_adapter_torrent::torrent_file;
use bw_core::torrent::Metainfo;
use bw_testkit::torrent::{TorrentBuilder, Version};

fn source(version: Version) -> Metainfo {
    let first = (0..40_000_u32).map(|index| (index % 251) as u8).collect();
    let second = (0..20_000_u32).map(|index| (index % 13) as u8).collect();
    let bytes = TorrentBuilder::new("t", version)
        .piece_length(16 * 1024)
        .file(&["a"], first)
        .file(&["b"], second)
        .tracker("https://tracker.example/announce")
        .build();
    Metainfo::parse(&bytes).expect("the test torrent parses")
}

fn keeps_the_torrent(version: Version) {
    let torrent = source(version);

    let given = torrent_file::of(&torrent);

    let (parsed, sources) = Metainfo::parse_with_sources(&given).expect("libtorrent's torrent parses");
    assert_eq!(parsed.info_bytes(), torrent.info_bytes());
    assert_eq!(parsed.info_hashes(), torrent.info_hashes());
    for index in 0..torrent.files().len() {
        assert_eq!(
            parsed.piece_layer(index),
            torrent.piece_layer(index),
            "file {index}"
        );
    }
    assert!(sources.trackers.is_empty(), "no tracker is given");
    assert!(sources.web_seeds.is_empty(), "no web seed is given");
}

#[test]
fn a_v1_torrent_keeps_its_info_and_loses_its_trackers() {
    keeps_the_torrent(Version::V1);
}

#[test]
fn a_v2_torrent_keeps_its_info_and_piece_layers() {
    let torrent = source(Version::V2);
    assert!(
        torrent.piece_layer(0).is_some(),
        "the test file is larger than a piece"
    );
    keeps_the_torrent(Version::V2);
}

#[test]
fn a_hybrid_torrent_keeps_its_info_and_piece_layers() {
    keeps_the_torrent(Version::Hybrid);
}
