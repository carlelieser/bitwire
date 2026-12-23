//! What a torrent is checked against beyond its form.

use bw_core::torrent::{Metainfo, MetainfoErrorKind, limits};
use bw_testkit::torrent::{Bencode, TorrentBuilder, Version};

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
    assert!(Metainfo::from_info(&sorted).is_ok());
    let unsorted = v2_info(&[leaf("b"), leaf("a")].concat());
    let refused = Metainfo::from_info(&unsorted).expect_err("refused");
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
    Metainfo::from_info(&deep(fits, 255)).expect("within the bounds");
    let refused = Metainfo::from_info(&deep(fits + 1, 255)).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::PathsTooLong);
    let many = limits::MAX_PATH_COMPONENTS / 51 + 1;
    let refused = Metainfo::from_info(&deep(many, 6)).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::PathsTooLong);
}
