//! The order a part store's slot is named in (§7.5): the slot's bytes
//! written and flushed, then the header's entry naming it written and
//! flushed, then the count that takes the entry in written and flushed,
//! and only then the piece reported verified. No byte of the slot is
//! written once its entry is, so a crash never leaves a name for bytes
//! that are not on disk.

use std::ops::Range;

use bw_core::path::PartHandle;
use bw_core::ports::SwarmEvent;
use bw_core::torrent::{HeaderWrite, PieceSet};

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
            SwarmEvent::PieceVerified(piece) if trial.is_stored(&parts, piece) => {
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
    let Some(naming) = slots.named_by(u64::from(piece)) else {
        panic!("piece {piece} was verified before its slot was named");
    };
    let start = slots.slot(u64::from(piece)).expect("a named slot");
    let slot = start..start + trial.suite.torrent().piece_length();
    let log = Log { accesses, store };
    let entry = log
        .first_write(&span(naming.entry), 0)
        .unwrap_or_else(|| panic!("piece {piece}'s slot was named by no write"));
    let last_byte = log.last_write(&slot, entry);
    let last_byte =
        last_byte.unwrap_or_else(|| panic!("piece {piece}'s slot was named before its bytes were written"));
    assert!(
        log.has_flush(last_byte..entry),
        "piece {piece}'s slot was named before its bytes were flushed"
    );
    let after = log.last_write(&slot, log.accesses.len());
    assert!(
        after.is_none_or(|last| last < entry),
        "piece {piece}'s slot was written after it was named"
    );
    let count = log.first_write(&span(naming.count), entry);
    let count = count.unwrap_or_else(|| panic!("piece {piece}'s entry was never counted"));
    assert!(
        log.has_flush(entry..count),
        "piece {piece}'s entry was counted before it was flushed"
    );
    assert!(
        log.has_flush(count..log.accesses.len()),
        "piece {piece} was verified before its slot's name was flushed"
    );
}

/// The accesses to one part store, in order.
struct Log {
    accesses: Vec<Access>,
    store: PartHandle,
}

impl Log {
    /// The first write to `range` at `from` or after.
    fn first_write(&self, range: &Range<u64>, from: usize) -> Option<usize> {
        let found = self.accesses[from..]
            .iter()
            .position(|access| self.writes_to(access, range));
        found.map(|index| from + index)
    }

    /// The last write to `range` before `end`.
    fn last_write(&self, range: &Range<u64>, end: usize) -> Option<usize> {
        self.accesses[..end]
            .iter()
            .rposition(|access| self.writes_to(access, range))
    }

    fn has_flush(&self, within: Range<usize>) -> bool {
        self.accesses[within].contains(&Access::Flush(self.store))
    }

    fn writes_to(&self, access: &Access, range: &Range<u64>) -> bool {
        let Access::Write(part, written) = access else {
            return false;
        };
        *part == self.store && written.start < range.end && range.start < written.end
    }
}

fn span(write: HeaderWrite) -> Range<u64> {
    write.offset..write.offset + write.bytes.len() as u64
}
