//! The torrent builder against hashes worked out apart from it, so the
//! core's parser is never checked against a builder that shares its
//! mistakes.

use bw_core::torrent::bencode::{Value, decode};
use bw_testkit::torrent::{Bencode, TorrentBuilder, Version, upstream};
use sha1::Sha1;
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

/// The info dictionary of a torrent's bytes, as they were sent.
fn info_of(torrent: &[u8]) -> Vec<u8> {
    let limits = bw_core::torrent::limits::DECODE;
    let Ok(Value::Dict(root)) = decode(torrent, limits) else {
        panic!("not a torrent");
    };
    let info = root.dict("info").expect("an info dictionary");
    torrent[info.span()].to_vec()
}

#[test]
fn libtorrent_s_own_torrents_hash_as_its_tests_say() {
    for vector in upstream::ALL {
        let info = info_of(vector.bytes);
        if let Some(v1) = vector.v1 {
            assert_eq!(hex(&Sha1::digest(&info)), v1, "{}", vector.name);
        }
        if let Some(v2) = vector.v2 {
            assert_eq!(hex(&Sha256::digest(&info)), v2, "{}", vector.name);
        }
    }
}

#[test]
fn the_builder_makes_libtorrent_s_v2_and_hybrid_torrents_byte_for_byte() {
    let one_piece = TorrentBuilder::new("test64K", Version::Hybrid)
        .piece_length(64 * 1024)
        .single(vec![0; 64 * 1024]);
    let many = |version| {
        TorrentBuilder::new("test1MB", version)
            .piece_length(64 * 1024)
            .single(vec![0; 1024 * 1024])
    };
    let pairs = [
        (one_piece, upstream::HYBRID_ONE_PIECE),
        (many(Version::Hybrid), upstream::HYBRID_MANY_PIECES),
        (many(Version::V2), upstream::V2_ONLY),
    ];
    for (builder, vector) in pairs {
        assert_eq!(builder.info_bytes(), info_of(vector.bytes), "{}", vector.name);
        let (_, sha256) = builder.info_hashes();
        assert_eq!(Some(hex(&sha256).as_str()), vector.v2, "{}", vector.name);
    }
}

#[test]
fn piece_layers_match_trees_worked_out_apart_up_to_256_kib_pieces() {
    let fixture = include_str!("../../fixtures/merkle.txt");
    let rows = fixture.lines().filter(|line| !line.starts_with('#'));
    for row in rows {
        let [piece_length, size, root, layer_hash] =
            <[&str; 4]>::try_from(row.split(' ').collect::<Vec<_>>()).expect("four columns");
        let piece_length: u64 = piece_length.parse().expect("a piece length");
        let size: u32 = size.parse().expect("a size");
        let data = (0..size).map(|index| (index % 251) as u8).collect();
        let builder = TorrentBuilder::new("f", Version::V2)
            .piece_length(piece_length)
            .single(data);
        let mut torrent = builder.root();
        let Some(Bencode::Dict(layers)) = torrent.entry("piece layers") else {
            panic!("piece layers");
        };
        let (key, Bencode::Bytes(layer)) = layers.iter().next().expect("one file over a piece") else {
            panic!("bytes");
        };
        assert_eq!(hex(key), root, "{row}");
        assert_eq!(hex(&Sha256::digest(layer)), layer_hash, "{row}");
    }
}
