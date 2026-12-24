//! Piece sets hold what they are given and read and write BEP 3 bitfields.

use bw_core::torrent::PieceSet;
use proptest::prelude::*;

#[test]
fn a_bitfield_puts_the_first_piece_in_the_high_bit() {
    let mut set = PieceSet::empty(10);
    assert!(set.insert(0) && set.insert(9));
    assert!(!set.insert(9), "already held");
    assert!(!set.insert(10), "past the end");
    assert_eq!(set.bitfield(), [0b1000_0000, 0b0100_0000]);
    assert_eq!((set.count(), set.len(), set.is_full()), (2, 10, false));
    assert_eq!(set.iter().collect::<Vec<_>>(), [0, 9]);
    assert!(set.remove(0) && !set.remove(0));
    assert!(PieceSet::full(10).is_full());
    assert!(PieceSet::empty(0).is_full() && PieceSet::empty(0).is_empty());
}

#[test]
fn refuses_bitfields_of_another_length_or_with_spare_bits_set() {
    assert_eq!(PieceSet::from_bitfield(&[0xff], 10), None);
    assert_eq!(PieceSet::from_bitfield(&[0xff, 0xc0, 0], 10), None);
    assert_eq!(
        PieceSet::from_bitfield(&[0xff, 0xe0], 10),
        None,
        "a bit past piece 9"
    );
    let set = PieceSet::from_bitfield(&[0xff, 0xc0], 10).expect("ten pieces");
    assert!(set.is_full());
}

proptest! {
    #[test]
    fn a_bitfield_reads_back_as_the_same_set(len in 0_u32..200, pieces in proptest::collection::vec(0_u32..200, 0..50)) {
        let mut set = PieceSet::empty(len);
        for piece in &pieces {
            set.insert(*piece);
        }
        let read = PieceSet::from_bitfield(set.bitfield(), len).expect("its own bitfield");
        prop_assert_eq!(&read, &set);
        let held: std::collections::BTreeSet<u32> = pieces.into_iter().filter(|piece| *piece < len).collect();
        prop_assert_eq!(set.iter().collect::<Vec<_>>(), held.into_iter().collect::<Vec<_>>());
    }
}
