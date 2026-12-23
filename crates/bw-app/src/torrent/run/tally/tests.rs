//! Each piece the session verifies costs the tally the same work at any
//! torrent size: the steps its loops take are counted, not timed.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use bw_core::torrent::{Metainfo, PieceSet, Selection};
use bw_testkit::torrent::{TorrentBuilder, Version};

use super::Tally;
use crate::torrent::add::fresh_progress;

/// A tally of a torrent of `pieces` pieces over two files, half of them
/// held already.
fn tally(pieces: u32) -> Tally {
    let piece = 16 * 1024;
    let half = vec![1; (pieces / 2 * piece) as usize];
    let builder = TorrentBuilder::new("big", Version::V1)
        .file(&["a.bin"], half.clone())
        .file(&["b.bin"], half);
    let torrent = Arc::new(Metainfo::parse(&builder.build()).expect("parses"));
    let priorities = Selection::all(&torrent).priorities().to_vec();
    let mut progress = fresh_progress(&torrent);
    progress.have = PieceSet::empty(pieces);
    (0..pieces / 2).for_each(|held| {
        progress.have.insert(held);
    });
    Tally::new(torrent, progress, priorities)
}

/// The steps one verified piece takes, from the event to its record.
fn steps_of_one_piece(pieces: u32) -> u64 {
    let mut tally = tally(pieces);
    let before = tally.steps.load(Ordering::Relaxed);
    tally.verified(pieces - 1);
    assert!(!tally.is_done());
    assert!(tally.has_pending());
    tally.record_flushed();
    let completed = tally.completed_bytes();
    assert_eq!(completed, u64::from(pieces / 2 + 1) * 16 * 1024);
    tally.steps.load(Ordering::Relaxed) - before
}

#[test]
fn a_verified_piece_costs_the_same_at_any_torrent_size() {
    assert_eq!(steps_of_one_piece(16), 1);
    assert_eq!(steps_of_one_piece(512), 1);
}

#[test]
fn the_tally_is_done_when_the_last_selected_piece_verifies() {
    let mut tally = tally(8);
    (4..7).for_each(|piece| tally.verified(piece));
    assert!(!tally.is_done());
    tally.verified(7);
    tally.verified(7);
    assert!(tally.is_done(), "every piece held, the last one once");
    tally.record_flushed();
    assert_eq!(tally.completed_bytes(), tally.selected_bytes());
}
