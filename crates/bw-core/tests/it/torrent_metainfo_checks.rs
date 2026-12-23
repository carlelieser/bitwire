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
