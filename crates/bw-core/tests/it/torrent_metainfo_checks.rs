//! What a torrent is checked against beyond its form, and against
//! torrents and hash trees made outside this repository.

use bw_core::torrent::merkle::{block_hash, layer_of_blocks, root_of_blocks, root_of_layer};
use bw_core::torrent::{Metainfo, MetainfoErrorKind, limits};
use bw_testkit::torrent::{Bencode, TorrentBuilder, Version, upstream};
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn refusal(torrent: &Bencode) -> MetainfoErrorKind {
    Metainfo::parse(&torrent.encode()).expect_err("refused").kind
}

/// A two-file torrent with `attr` set on its first file in its v1 list.
fn with_first_file_attr(version: Version, attr: &str) -> Bencode {
    let mut root = TorrentBuilder::new("t", version)
        .file(&["a"], vec![1; 20_000])
        .file(&["b"], vec![2; 100])
        .root();
    let Some(Bencode::List(files)) = root.entry("info").and_then(|info| info.entry("files")) else {
        panic!("a file list");
    };
    files[0].insert("attr", Bencode::text(attr));
    root
}

#[test]
fn a_link_with_bytes_of_its_own_is_refused() {
    let torrent = with_first_file_attr(Version::V1, "l");
    assert_eq!(refusal(&torrent), MetainfoErrorKind::SymlinkWithData);
}

#[test]
fn a_hybrid_whose_lists_differ_in_attributes_is_refused() {
    let torrent = with_first_file_attr(Version::Hybrid, "x");
    assert_eq!(refusal(&torrent), MetainfoErrorKind::HybridMismatch);
}

#[test]
fn a_single_file_hybrid_whose_v2_file_has_another_name_is_refused() {
    let mut root = TorrentBuilder::new("disk.iso", Version::Hybrid)
        .single(vec![7; 40_000])
        .root();
    let Some(Bencode::Dict(tree)) = root.entry("info").and_then(|info| info.entry("file tree")) else {
        panic!("a file tree");
    };
    let file = tree.remove(b"disk.iso".as_slice()).expect("the one file");
    tree.insert(b"other.iso".to_vec(), file);
    assert_eq!(refusal(&root), MetainfoErrorKind::HybridMismatch);
}

/// A v2 file tree's entry for a one-piece file named `name`.
fn leaf(name: &str) -> Vec<u8> {
    let mut bytes = format!("{}:{name}d0:d6:lengthi10e11:pieces root32:", name.len()).into_bytes();
    bytes.extend_from_slice(&[7; 32]);
    bytes.extend_from_slice(b"ee");
    bytes
}

/// A v2 info dictionary named `t` whose file tree holds `entries`.
fn v2_info(entries: &[u8]) -> Vec<u8> {
    let mut info = b"d9:file treed".to_vec();
    info.extend_from_slice(entries);
    info.extend_from_slice(b"e12:meta versioni2e4:name1:t12:piece lengthi16384ee");
    info
}

#[test]
fn a_v2_file_tree_out_of_order_is_refused() {
    let sorted = v2_info(&[leaf("a"), leaf("b")].concat());
    assert!(Metainfo::from_stored_info(&sorted).is_ok());
    let unsorted = v2_info(&[leaf("b"), leaf("a")].concat());
    let refused = Metainfo::from_stored_info(&unsorted).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::InvalidFileTree);
}

/// A v2 info dictionary of `files` files, all in one folder 50 deep (a
/// v2 tree's nesting is bounded by the decode's depth too) whose folders'
/// names are `name_bytes` long, as the files' names are.
fn deep(files: usize, name_bytes: usize) -> Vec<u8> {
    let mut entries = Vec::new();
    for file in 0..files {
        entries.extend(leaf(&format!("{file:0name_bytes$}")));
    }
    for depth in (0..50).rev() {
        let name = format!("{depth:0name_bytes$}");
        entries = [format!("{}:{name}d", name.len()).as_bytes(), &entries, b"e"].concat();
    }
    v2_info(&entries)
}

#[test]
fn paths_too_long_in_all_are_refused_though_the_tree_names_each_folder_once() {
    let fits = limits::MAX_PATH_BYTES / (51 * 255);
    Metainfo::from_stored_info(&deep(fits, 255)).expect("within the bounds");
    let refused = Metainfo::from_stored_info(&deep(fits + 1, 255)).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::PathsTooLong);
    let many = limits::MAX_PATH_COMPONENTS / 51 + 1;
    let refused = Metainfo::from_stored_info(&deep(many, 6)).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::PathsTooLong);
}

#[test]
fn libtorrent_s_own_torrents_parse_to_the_hashes_its_tests_assert() {
    let named = upstream::ALL
        .iter()
        .filter(|vector| vector.name != upstream::INVALID_NAME_2.name);
    for vector in named {
        let torrent =
            Metainfo::parse(vector.bytes).unwrap_or_else(|error| panic!("{}: {error}", vector.name));
        let hashes = torrent.info_hashes();
        let v1 = hashes.v1().map(|hash| hex(&hash));
        let v2 = hashes.v2().map(|hash| hex(&hash));
        let root = torrent.files().first().and_then(|file| file.pieces_root);
        let expected = [vector.v1, vector.v2, vector.root];
        let found = [v1, v2, root.map(|root| hex(&root))];
        for (expected, found) in expected.into_iter().zip(found) {
            if let Some(expected) = expected {
                assert_eq!(found.as_deref(), Some(expected), "{}", vector.name);
            }
        }
    }
}

#[test]
fn libtorrent_s_torrent_named_dot_dot_is_refused_as_nameless() {
    let refused = Metainfo::parse(upstream::INVALID_NAME_2.bytes).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::MissingName);
}

/// The root of a file whose bytes are `data`, as the core works it out.
fn core_root(data: &[u8], piece_length: u64) -> ([u8; 32], Vec<[u8; 32]>) {
    let blocks: Vec<[u8; 32]> = data.chunks(16 * 1024).map(block_hash).collect();
    if data.len() as u64 <= piece_length {
        return (root_of_blocks(&blocks).expect("a block"), Vec::new());
    }
    let layer = layer_of_blocks(&blocks, piece_length);
    (root_of_layer(&layer, piece_length).expect("a piece"), layer)
}

#[test]
fn the_core_s_hash_trees_match_trees_worked_out_apart() {
    let fixture = include_str!("../../../bw-testkit/fixtures/merkle.txt");
    for row in fixture.lines().filter(|line| !line.starts_with('#')) {
        let [piece_length, size, root, layer_hash] =
            <[&str; 4]>::try_from(row.split(' ').collect::<Vec<_>>()).expect("four columns");
        let piece_length: u64 = piece_length.parse().expect("a piece length");
        let size: u32 = size.parse().expect("a size");
        let data: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
        let (core_root, layer) = core_root(&data, piece_length);
        assert_eq!(hex(&core_root), root, "{row}");
        if !layer.is_empty() {
            assert_eq!(hex(&Sha256::digest(layer.concat())), layer_hash, "{row}");
        }
        let builder = TorrentBuilder::new("f", Version::V2)
            .piece_length(piece_length)
            .single(data);
        let torrent = Metainfo::parse(&builder.build()).unwrap_or_else(|error| panic!("{row}: {error}"));
        assert_eq!(torrent.files()[0].pieces_root, Some(core_root), "{row}");
    }
}

#[test]
fn a_padding_file_keeps_its_piece_space_and_is_never_written() {
    let torrent = Metainfo::parse(&with_first_file_attr(Version::V1, "p").encode()).expect("parses");
    let files = torrent.files();
    assert!(!files[0].is_written() && files[0].place.is_none());
    assert_eq!((files[1].offset, files[1].size), (20_000, 100));
    assert_eq!(torrent.total_size(), 100);
    assert_eq!(torrent.piece_count(), 20_100_u64.div_ceil(16 * 1024));
}

#[test]
fn a_v2_file_sixty_four_folders_deep_parses() {
    let mut entries = leaf("f");
    for depth in (0..limits::MAX_PATH_DEPTH).rev() {
        entries = [format!("2:{depth:02}d").as_bytes(), &entries, b"e"].concat();
    }
    let torrent = [b"d4:info".as_slice(), &v2_info(&entries), b"e"].concat();
    let parsed = Metainfo::parse(&torrent).expect("within the depth bounds");
    assert_eq!(
        parsed.path(0).len(),
        limits::MAX_PATH_DEPTH + 2,
        "t, 64 folders, f"
    );
}
