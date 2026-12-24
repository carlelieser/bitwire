//! The order a part store's slot is named in (§7.5): when its piece is
//! first written, the header's entry naming the slot written and flushed,
//! then the count that takes the entry in written and flushed, and only
//! then any byte of the piece in the slot. A slot is named once in a
//! session, and slots are named one at a time, in slot order, so the
//! count only ever rises by one over an entry already flushed. So a crash
//! never leaves bytes in a slot the header does not name, nor a count
//! over an entry not on disk, and a piece in flight never waits on
//! another.

use std::ops::Range;

use bw_core::path::PartHandle;
use bw_core::ports::SwarmEvent;
use bw_core::torrent::{HeaderWrite, PieceSet};

use super::{Suite, Trial, next};
use crate::fakes::Access;

pub(super) async fn a_slot_is_named_before_its_bytes_are_written(suite: &Suite<'_>, skipped: usize) {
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
    let room = trial.slots(store).await.layout().header_len();
    let log = Log {
        accesses: trial.storage.accesses(),
        store,
    };
    names_one_slot_at_a_time(&log, room);
    session.leave().await.expect("leave");
    assert!(named > 0, "no piece was written to the part store");
}

/// Where the header's count sits, and where its entries start (§6.3).
const COUNT_AT: u64 = 6;
const ENTRIES_AT: u64 = 10;
const ENTRY: u64 = 4;

/// What a write to the store's header is.
#[derive(Clone, Copy)]
enum HeaderPart {
    Count,
    Entry(u64),
}

/// Checks that the store's slots were named one at a time, in slot
/// order: an entry written only while its slot is the next to count, and
/// the count written only once that entry is flushed.
fn names_one_slot_at_a_time(log: &Log, room: u64) {
    let mut counted = 0;
    let mut entry: Option<(u64, bool)> = None;
    for access in &log.accesses {
        match log.header_part(access, room) {
            Some(HeaderPart::Entry(slot)) => {
                let is_next = slot == counted && entry.is_none();
                assert!(
                    is_next,
                    "slot {slot}'s entry was written while slot {counted} was the next to name"
                );
                entry = Some((slot, false));
            }
            Some(HeaderPart::Count) => {
                assert_eq!(
                    entry,
                    Some((counted, true)),
                    "the part store's count was raised before slot {counted}'s entry was flushed"
                );
                counted += 1;
                entry = None;
            }
            None if *access == Access::Flush(log.store) => {
                entry = entry.map(|(slot, _)| (slot, true));
            }
            None => {}
        }
    }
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
    let entry = span(naming.entry);
    let first_entry = log
        .first_write(&entry, 0)
        .unwrap_or_else(|| panic!("piece {piece}'s slot was named by no write"));
    let entries = log.accesses.iter().filter(|access| log.writes_to(access, &entry));
    assert_eq!(entries.count(), 1, "piece {piece}'s slot was named twice");
    let count = log.first_write(&span(naming.count), first_entry);
    let count = count.unwrap_or_else(|| panic!("piece {piece}'s entry was never counted"));
    assert!(
        log.has_flush(first_entry..count),
        "piece {piece}'s entry was counted before it was flushed"
    );
    let first_byte = log.first_write(&slot, 0);
    let first_byte = first_byte.unwrap_or_else(|| panic!("piece {piece}'s slot holds none of its bytes"));
    let is_named_first = count < first_byte && log.has_flush(count..first_byte);
    assert!(
        is_named_first,
        "piece {piece}'s slot was written before it was named"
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

    /// The part of the header below `room` that `access` writes, when it
    /// writes the count or one entry; a write of the whole prefix, as at
    /// the store's creation, is neither.
    fn header_part(&self, access: &Access, room: u64) -> Option<HeaderPart> {
        let Access::Write(part, written) = access else {
            return None;
        };
        match written.start {
            _ if *part != self.store => None,
            start if start < COUNT_AT => None,
            start if start < ENTRIES_AT => Some(HeaderPart::Count),
            start if start < room => Some(HeaderPart::Entry((start - ENTRIES_AT) / ENTRY)),
            _ => None,
        }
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
