//! The order a part store's slot is named in (§7.5): the slot's bytes
//! written and flushed, then the header entry naming it written and
//! flushed, and only then the piece reported verified, so a crash never
//! leaves a name for bytes that are not on disk.

use std::ops::Range;

use bw_core::path::PartHandle;
use bw_core::ports::SwarmEvent;
use bw_core::torrent::PieceSet;

use super::{Suite, Trial, next};
use crate::fakes::Access;

pub(super) async fn a_slot_is_named_after_its_bytes_are_flushed(suite: &Suite<'_>, skipped: usize) {
    let trial = suite.trial(11);
    let parts = trial.parts(&[skipped]).await;
    let store = trial.part_store().await;
    let count = suite.piece_count();
    let job = trial.job(&parts, Some(store), PieceSet::empty(count));
    let mut session = trial.join(job).await;
    let mut named = 0;
    for _ in 0..=4 * count {
        match next(session.as_mut(), "a piece or Finished").await {
            SwarmEvent::PieceVerified(piece) if trial.uses_store(&parts, piece) => {
                is_named(&trial, store, piece).await;
                named += 1;
            }
            SwarmEvent::PieceVerified(_) | SwarmEvent::PieceFailed(_) => {}
            SwarmEvent::Finished => break,
            other => panic!("unexpected event while fetching: {other:?}"),
        }
    }
    session.leave().await.expect("leave");
    assert!(named > 0, "no piece was written to the part store");
}

/// Checks the writes and flushes made before `piece` was reported
/// verified.
async fn is_named(trial: &Trial<'_>, store: PartHandle, piece: u32) {
    let accesses = trial.storage.accesses();
    let slots = trial.slots(store).await;
    let Some((offset, entry)) = slots.entry(u64::from(piece)) else {
        panic!("piece {piece} was verified before its slot was named");
    };
    let start = slots.slot(u64::from(piece)).expect("a named slot");
    let slot = start..start + trial.suite.torrent().piece_length();
    let header = offset..offset + entry.len() as u64;
    let is_write_to = |access: &Access, range: &Range<u64>| writes_to(access, store, range);
    let is_flush = |access: &Access| *access == Access::Flush(store);
    let naming = accesses.iter().rposition(|access| is_write_to(access, &header));
    let naming = naming.unwrap_or_else(|| panic!("piece {piece}'s slot was named by no write"));
    let last_byte = accesses[..naming]
        .iter()
        .rposition(|access| is_write_to(access, &slot));
    let last_byte =
        last_byte.unwrap_or_else(|| panic!("piece {piece}'s slot was named before its bytes were written"));
    assert!(
        accesses[last_byte..naming].iter().any(is_flush),
        "piece {piece}'s slot was named before its bytes were flushed"
    );
    assert!(
        accesses[naming..].iter().any(is_flush),
        "piece {piece} was verified before its slot's name was flushed"
    );
}

fn writes_to(access: &Access, store: PartHandle, range: &Range<u64>) -> bool {
    let Access::Write(part, written) = access else {
        return false;
    };
    *part == store && overlaps(written, range)
}

fn overlaps(left: &Range<u64>, right: &Range<u64>) -> bool {
    left.start < right.end && right.start < left.end
}
