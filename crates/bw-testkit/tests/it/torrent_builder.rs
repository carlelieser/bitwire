//! The torrent builder against hashes worked out apart from it, so the
//! core's parser is never checked against a builder that shares its
//! mistakes.

use bw_testkit::torrent::{TorrentBuilder, Version};
use sha2::{Digest as _, Sha256};

fn first() -> Vec<u8> {
    (0..40).flat_map(|_| 0..=255_u8).collect()
}

fn second() -> Vec<u8> {
    (0..40_000_u32).map(|index| (index * 7 % 251) as u8).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn a_v1_single_file_torrent_hashes_as_bep_3_says() {
    let (sha1, _) = TorrentBuilder::new("a.bin", Version::V1)
        .single(first())
        .info_hashes();
    assert_eq!(hex(&sha1), "eacb97ed145d39f94b789979205fe244dff457ce");
}

#[test]
fn a_v2_torrent_hashes_and_roots_its_files_as_bep_52_says() {
    let builder = TorrentBuilder::new("t", Version::V2)
        .file(&["a"], first())
        .file(&["b"], second());
    let (_, sha256) = builder.info_hashes();
    assert_eq!(
        hex(&sha256),
        "2d13bb1946f139198b2b1b0a8ac58f7a9af8e55dd1983fcf1c38db8bcee4a66d"
    );
    let mut root = builder.root();
    let Some(bw_testkit::torrent::Bencode::Dict(layers)) = root.entry("piece layers") else {
        panic!("piece layers");
    };
    let (key, layer) = layers.iter().next().expect("one file over a piece");
    assert_eq!(
        hex(key),
        "64824cf81b2ac8c4eafa2be687b8741af3f643acbf230a64e0544b2244842cb2"
    );
    let bw_testkit::torrent::Bencode::Bytes(layer) = layer else {
        panic!("bytes")
    };
    let blocks: Vec<u8> = second()
        .chunks(16 * 1024)
        .flat_map(|block| Sha256::digest(block).to_vec())
        .collect();
    assert_eq!(layer, &blocks, "one hash per 16 KiB piece");
}
