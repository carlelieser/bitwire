//! The part store's header (A-87): its format, read back as written, and
//! refused whole when any part of it does not fit.

use bw_core::torrent::{DamagedHeader, PartStoreLayout, SlotTable};

use crate::support::part_store::five_shared;

const PIECE: u64 = 16 * 1024;

/// A store's size large enough for every slot.
const LARGE: u64 = 1 << 30;

fn read(layout: &PartStoreLayout, header: &[u8], size: u64) -> Result<Option<SlotTable>, DamagedHeader> {
    SlotTable::read(layout.clone(), header, size)
}

#[test]
fn a_header_reads_back_as_written() {
    let torrent = five_shared();
    let layout = PartStoreLayout::of(&torrent);
    let empty = SlotTable::new(layout.clone());
    assert_eq!(
        empty.header(),
        b"BWPS\x01\x00\x00\x00\x00\x00",
        "a new store's header"
    );
    assert_eq!(read(&layout, &empty.header(), 10), Ok(Some(empty)), "no entry");
    let mut one = SlotTable::new(layout.clone());
    one.take(3);
    one.name(3);
    assert_eq!(
        read(&layout, &one.header(), LARGE),
        Ok(Some(one.clone())),
        "one entry"
    );
    let mut many = SlotTable::new(layout.clone());
    for piece in [4, 1, 6] {
        many.take(piece);
        many.name(piece);
    }
    let header = many.header();
    let mut expected = b"BWPS\x01\x00\x03\x00\x00\x00".to_vec();
    expected.extend([4, 0, 0, 0, 1, 0, 0, 0, 6, 0, 0, 0]);
    assert_eq!(header, expected, "entries in slot order");
    let read = read(&layout, &header, LARGE).expect("reads").expect("a header");
    assert_eq!(read, many, "many entries");
    assert_eq!(
        read.slot(6),
        Some(layout.header_len() + 2 * PIECE),
        "piece 6's slot"
    );
}

#[test]
fn a_store_without_a_header_is_new() {
    let layout = PartStoreLayout::of(&five_shared());
    for (case, head) in [
        ("empty", &[][..]),
        ("short", &b"BWPS\x01"[..]),
        ("zeros", &[0; 10][..]),
    ] {
        assert_eq!(read(&layout, head, head.len() as u64), Ok(None), "{case}");
    }
}

/// A header naming pieces 4 and 1, with one edit per check it must fail:
/// the edited header, the store's size, and the damage expected.
fn damaged(layout: &PartStoreLayout) -> Vec<(&'static str, Vec<u8>, u64, DamagedHeader)> {
    let mut table = SlotTable::new(layout.clone());
    for piece in [4, 1] {
        table.take(piece);
        table.name(piece);
    }
    let good = table.header();
    let edit = |at: usize, bytes: &[u8]| {
        let mut header = good.clone();
        header[at..at + bytes.len()].copy_from_slice(bytes);
        header
    };
    let short = good[..good.len() - 1].to_vec();
    let last_slot = layout.header_len() + PIECE;
    use DamagedHeader::{Length, NotShared, PastEnd, Twice, Unmarked, Version};
    vec![
        ("unmarked", edit(0, b"X"), LARGE, Unmarked),
        ("the next version", edit(4, &[2, 0]), LARGE, Version(2)),
        ("cut short", short, LARGE, Length),
        ("more slots than room", edit(6, &[6, 0, 0, 0]), LARGE, Length),
        (
            "a piece past the last",
            edit(14, &[99, 0, 0, 0]),
            LARGE,
            NotShared(99),
        ),
        (
            "a piece no two files share",
            edit(14, &[0; 4]),
            LARGE,
            NotShared(0),
        ),
        ("one piece twice", edit(14, &[4, 0, 0, 0]), LARGE, Twice(4)),
        ("a slot past the end", good.clone(), last_slot, PastEnd(1)),
    ]
}

#[test]
fn a_damaged_header_is_refused_whole() {
    let layout = PartStoreLayout::of(&five_shared());
    for (case, header, size, damage) in damaged(&layout) {
        assert_eq!(read(&layout, &header, size), Err(damage), "{case}");
    }
}
