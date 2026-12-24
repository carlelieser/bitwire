//! The part store's layout: a slot for each piece two written files
//! share, the same whichever files are selected.

use bw_core::torrent::{FileSpan, Metainfo, PartStoreLayout, StoredSpan};
use bw_testkit::torrent::{TorrentBuilder, Version};

const PIECE: u64 = 16 * 1024;

fn torrent(version: Version) -> Metainfo {
    let builder = TorrentBuilder::new("t", version)
        .file(&["a"], vec![1; 40_000])
        .file(&["b"], vec![2; 100])
        .file(&["c"], vec![3; 20_000]);
    Metainfo::parse(&builder.build()).expect("parses")
}

#[test]
fn only_pieces_two_written_files_share_get_a_slot() {
    let torrent = torrent(Version::V1);
    let layout = PartStoreLayout::of(&torrent);
    assert_eq!(layout.len(), PIECE, "a, b, and c all meet in piece 2");
    assert_eq!(layout.slot(2), Some(0));
    assert_eq!(
        (layout.slot(0), layout.slot(1), layout.slot(3)),
        (None, None, None)
    );
    let span = FileSpan {
        file: 1,
        range: 0..100,
    };
    let within = 40_000 - 2 * PIECE;
    assert_eq!(layout.place(&torrent, 2, &span), Some(within..within + 100));
}

#[test]
fn a_file_s_stored_bytes_are_its_spans_of_shared_pieces() {
    let torrent = torrent(Version::V1);
    let layout = PartStoreLayout::of(&torrent);
    let start = 40_000 - 2 * PIECE;
    assert_eq!(
        layout.spans_of_file(&torrent, 0),
        [StoredSpan {
            piece: 2,
            store: 0..start,
            file: 2 * PIECE..40_000
        }]
    );
    assert_eq!(layout.spans_of_file(&torrent, 1).len(), 1, "inside one piece");
    let tail = &layout.spans_of_file(&torrent, 2)[0];
    assert_eq!(
        (tail.piece, tail.store.start, tail.file.start),
        (2, start + 100, 0)
    );
}

#[test]
fn torrents_that_align_files_to_pieces_need_no_store() {
    for version in [Version::V2, Version::Hybrid] {
        assert!(PartStoreLayout::of(&torrent(version)).is_empty(), "{version:?}");
    }
}
