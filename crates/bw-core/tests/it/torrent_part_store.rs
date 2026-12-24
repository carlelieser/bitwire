//! The part store: a slot, taken and named on first write, for each
//! piece two written files share; a header that names each slot; and a
//! bound on its size for the selected files.

use bw_core::torrent::{
    FilePriority, FileSpan, HeaderWrite, Metainfo, PartStoreLayout, SlotTable, StoredSpan, Taken,
};
use bw_testkit::torrent::{TorrentBuilder, Version};

const PIECE: u64 = 16 * 1024;

/// Files a, b, and c all meet in piece 2.
fn torrent(version: Version) -> Metainfo {
    let builder = TorrentBuilder::new("t", version)
        .file(&["a"], vec![1; 40_000])
        .file(&["b"], vec![2; 100])
        .file(&["c"], vec![3; 20_000]);
    Metainfo::parse(&builder.build()).expect("parses")
}

/// Files a and b share piece 1, b and c piece 2.
fn two_shared() -> Metainfo {
    let builder = TorrentBuilder::new("t", Version::V1)
        .file(&["a"], vec![1; 20_000])
        .file(&["b"], vec![2; 20_000])
        .file(&["c"], vec![3; 20_000]);
    Metainfo::parse(&builder.build()).expect("parses")
}

fn table(torrent: &Metainfo) -> SlotTable {
    SlotTable::new(PartStoreLayout::of(torrent))
}

#[test]
fn only_pieces_two_written_files_share_take_a_slot() {
    let torrent = torrent(Version::V1);
    let mut table = table(&torrent);
    let header = PartStoreLayout::of(&torrent).header_len();
    assert_eq!(header, 14, "a mark, a version, a count, and room for one entry");
    assert_eq!((table.take(0), table.take(1), table.take(3)), (None, None, None));
    assert_eq!(table.take(2).map(|taken| taken.start), Some(header));
    let span = FileSpan {
        file: 1,
        range: 0..100,
    };
    let within = header + 40_000 - 2 * PIECE;
    assert_eq!(table.place(&torrent, 2, &span), Some(within..within + 100));
}

fn start(taken: Option<Taken>) -> Option<u64> {
    taken.map(|taken| taken.start)
}

#[test]
fn a_piece_takes_the_next_slot_when_first_written() {
    let torrent = two_shared();
    let mut table = table(&torrent);
    let header = PartStoreLayout::of(&torrent).header_len();
    assert_eq!(table.slot(2), None, "no slot before a write");
    assert_eq!(
        start(table.take(2)),
        Some(header),
        "the first slot, whatever the piece"
    );
    assert_eq!(start(table.take(1)), Some(header + PIECE));
    assert_eq!(start(table.take(2)), Some(header), "a piece keeps its slot");
    assert_eq!(table.taken(), 2);
}

#[test]
fn a_slot_is_named_when_taken_whatever_other_pieces_hold() {
    let torrent = two_shared();
    let mut table = table(&torrent);
    let first = table.take(2).and_then(|taken| taken.naming);
    let first = first.expect("slot 0 is named when taken");
    assert_eq!(
        (first.entry, first.count),
        (
            HeaderWrite {
                offset: 10,
                bytes: 2u32.to_le_bytes()
            },
            HeaderWrite {
                offset: 6,
                bytes: 1u32.to_le_bytes()
            }
        )
    );
    let second = table.take(1).and_then(|taken| taken.naming);
    let second = second.expect("slot 1 is named while piece 2 is in flight");
    assert_eq!(
        (second.entry.offset, second.count.bytes),
        (14, 2u32.to_le_bytes())
    );
    assert_eq!(table.take(2).and_then(|taken| taken.naming), None, "named once");
    assert_eq!(table.named_by(2), Some(first));
}

#[test]
fn a_slot_the_header_does_not_count_is_taken_again() {
    let torrent = two_shared();
    let layout = PartStoreLayout::of(&torrent);
    let mut counted = SlotTable::new(layout.clone());
    counted.take(2);
    let mut read = SlotTable::read(layout.clone(), &counted.header(), 1 << 30)
        .expect("reads")
        .expect("a header");
    let start = layout.header_len();
    assert_eq!((read.slot(2), read.slot(1)), (Some(start), None));
    let taken = read.take(1).expect("piece 1 is shared");
    assert_eq!(taken.start, start + PIECE, "piece 1's slot was never counted");
    assert!(taken.naming.is_some(), "and is named again");
}

#[test]
fn the_bound_counts_the_shared_pieces_of_the_selection() {
    use FilePriority::{Normal, Skip};
    let torrent = two_shared();
    let layout = PartStoreLayout::of(&torrent);
    let header = layout.header_len();
    let cases = [
        ([Normal, Skip, Normal], 2),
        ([Skip, Skip, Normal], 1),
        ([Normal, Normal, Normal], 0),
        ([Skip, Skip, Skip], 0),
    ];
    for (priorities, slots) in cases {
        assert_eq!(
            layout.bound(&torrent, &priorities),
            header + slots * PIECE,
            "{priorities:?}"
        );
    }
}

#[test]
fn a_file_s_stored_bytes_are_its_spans_of_shared_pieces_with_a_slot() {
    let torrent = torrent(Version::V1);
    let mut table = table(&torrent);
    assert!(table.spans_of_file(&torrent, 0).is_empty(), "no slot yet");
    let header = table.take(2).expect("piece 2 is shared").start;
    let start = header + 40_000 - 2 * PIECE;
    assert_eq!(
        table.spans_of_file(&torrent, 0),
        [StoredSpan {
            piece: 2,
            store: header..start,
            file: 2 * PIECE..40_000
        }]
    );
    assert_eq!(table.spans_of_file(&torrent, 1).len(), 1, "inside one piece");
    let tail = &table.spans_of_file(&torrent, 2)[0];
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
