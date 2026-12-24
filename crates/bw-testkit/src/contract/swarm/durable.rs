//! Fetching until `Finished`, and the rule that a piece is reported
//! `Durable` only after a flush that covers each of its bytes (A-90): the
//! core records a piece verified from that event alone.

use std::ops::Range;

use bw_core::path::PartHandle;
use bw_core::ports::{SwarmEvent, SwarmSession};
use bw_core::torrent::PieceSet;

use super::{MAX_STATS, Trial};
use crate::fakes::Access;

impl Trial<'_> {
    /// The pieces verified until `Finished`, each reported durable after
    /// its bytes in `parts` and `store` were flushed. A piece may fail and
    /// come again, but not without end: the wait is bounded by a count of
    /// events.
    pub(super) async fn fetch_all(
        &self,
        session: &mut dyn SwarmSession,
        parts: &[Option<PartHandle>],
        store: Option<PartHandle>,
    ) -> PieceSet {
        let count = self.suite.piece_count();
        let (mut verified, mut durable) = (PieceSet::empty(count), PieceSet::empty(count));
        for _ in 0..MAX_STATS * (2 + 8 * count as usize) {
            match session.next_event().await {
                SwarmEvent::Stats(_) => {}
                SwarmEvent::PieceVerified(piece) => {
                    assert!(verified.insert(piece), "piece {piece} verified twice")
                }
                SwarmEvent::Durable { pieces } => {
                    for piece in pieces {
                        self.is_durable(parts, store, piece).await;
                        durable.insert(piece);
                    }
                }
                SwarmEvent::PieceFailed(_) => {}
                SwarmEvent::Finished => {
                    let lost = verified.iter().find(|&piece| !durable.contains(piece));
                    assert_eq!(lost, None, "a piece verified but never reported durable");
                    return verified;
                }
                other => panic!("unexpected event while fetching: {other:?}"),
            }
        }
        panic!("no Finished after {} pieces", verified.count());
    }

    /// Checks that every write to `piece`'s bytes was followed by a flush
    /// of its part before the piece was reported durable.
    async fn is_durable(&self, parts: &[Option<PartHandle>], store: Option<PartHandle>, piece: u32) {
        let accesses = self.storage.accesses();
        for (part, range) in self.places(parts, store, piece).await {
            let is_write = |access: &Access| writes_to(access, part, &range);
            let Some(last) = accesses.iter().rposition(is_write) else {
                continue;
            };
            let is_flushed = accesses[last..].contains(&Access::Flush(part));
            assert!(
                is_flushed,
                "piece {piece} was reported durable before its bytes were flushed"
            );
        }
    }

    /// Where each byte of `piece` sits: its file's part, or its slot.
    async fn places(
        &self,
        parts: &[Option<PartHandle>],
        store: Option<PartHandle>,
        piece: u32,
    ) -> Vec<(PartHandle, Range<u64>)> {
        let torrent = self.suite.torrent();
        let mut places = Vec::new();
        for span in torrent.spans_of_piece(u64::from(piece)) {
            let place = match (parts[span.file], store) {
                (Some(part), _) => Some((part, span.range.clone())),
                (None, Some(store)) => {
                    let slots = self.slots(store).await;
                    let placed = slots.place(torrent, u64::from(piece), &span);
                    placed.map(|range| (store, range))
                }
                (None, None) => None,
            };
            places.extend(place);
        }
        places
    }
}

fn writes_to(access: &Access, part: PartHandle, range: &Range<u64>) -> bool {
    let Access::Write(written_to, written) = access else {
        return false;
    };
    *written_to == part && written.start < range.end && range.start < written.end
}
