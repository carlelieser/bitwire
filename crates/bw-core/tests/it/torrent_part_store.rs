//! The part store: a slot, taken on first write, for each piece two
//! written files share; a header that names each slot; and a bound on
//! its size for the selected files.

use bw_core::torrent::{
    DamagedHeader, FilePriority, FileSpan, Metainfo, PartStoreLayout, SlotTable, StoredSpan,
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
    assert_eq!(header, 12, "a mark, a count, and one entry");
    assert_eq!((table.take(0), table.take(1), table.take(3)), (None, None, None));
    assert_eq!(table.take(2), Some(header));
    let span = FileSpan {
        file: 1,
        range: 0..100,
    };
    let within = header + 40_000 - 2 * PIECE;
    assert_eq!(table.place(&torrent, 2, &span), Some(within..within + 100));
}

#[test]
fn a_piece_takes_the_lowest_free_slot_when_first_written() {
    let torrent = two_shared();
    let mut table = table(&torrent);
    let header = PartStoreLayout::of(&torrent).header_len();
    assert_eq!(table.slot(2), None, "no slot before a write");
    assert_eq!(table.take(2), Some(header), "the first slot, whatever the piece");
    assert_eq!(table.take(1), Some(header + PIECE));
    assert_eq!(table.take(2), Some(header), "a piece keeps its slot");
    assert_eq!(table.taken(), 2);
}

#[test]
fn a_slot_the_header_does_not_name_is_free_again() {
    let torrent = two_shared();
    let layout = PartStoreLayout::of(&torrent);
    let mut header = SlotTable::new(layout.clone()).header();
    let mut taken = SlotTable::new(layout.clone());
    taken.take(2);
    taken.take(1);
    let (offset, entry) = taken.entry(1).expect("piece 1 has a slot");
    let at = usize::try_from(offset).expect("small");
    header[at..at + entry.len()].copy_from_slice(&entry);
    let mut read = SlotTable::read(layout.clone(), &header).expect("reads");
    let start = layout.header_len();
    assert_eq!((read.slot(1), read.slot(2)), (Some(start + PIECE), None));
    assert_eq!(read.take(2), Some(start), "piece 2's slot was never named");
}

#[test]
fn a_header_reads_back_as_written() {
    let torrent = two_shared();
    let layout = PartStoreLayout::of(&torrent);
    let mut table = SlotTable::new(layout.clone());
    table.take(2);
    let header = table.header();
    assert_eq!(header.len() as u64, layout.header_len());
    let read = SlotTable::read(layout.clone(), &header).expect("reads");
    assert_eq!(read.slot(2), Some(layout.header_len()), "piece 2's slot");
    assert_eq!(read, table);
}

#[test]
fn a_header_of_another_store_is_refused() {
    let layout = PartStoreLayout::of(&two_shared());
    let mut table = SlotTable::new(layout.clone());
    table.take(1);
    table.take(2);
    let good = table.header();
    let entry = |rank: usize| 8 + 4 * rank;
    let mut unmarked = good.clone();
    unmarked[0] ^= 1;
    let mut twice = good.clone();
    twice.copy_within(entry(0)..entry(1), entry(1));
    let mut past = good.clone();
    past[entry(1)] = 3;
    let other = SlotTable::new(PartStoreLayout::of(&torrent(Version::V1))).header();
    let cases = [
        ("unmarked", unmarked),
        ("one slot twice", twice),
        ("a slot past the last", past),
        ("another torrent's", other),
        ("cut short", good[..good.len() - 1].to_vec()),
    ];
    for (case, header) in cases {
        let read = SlotTable::read(layout.clone(), &header);
        assert_eq!(read, Err(DamagedHeader), "{case}");
    }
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
    let header = table.take(2).expect("piece 2 is shared");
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
