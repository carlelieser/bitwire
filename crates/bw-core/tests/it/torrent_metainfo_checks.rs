//! What a torrent is checked against beyond its form.

use bw_core::torrent::{Metainfo, MetainfoErrorKind};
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
