//! Fetching until `Finished`, and the rule that a piece is reported
//! `Durable` only once it was reported verified in the session, and after
//! a flush that covers each of its bytes written there (A-90): the core
//! records a piece verified from that event alone.

use std::ops::Range;

use bw_core::path::PartHandle;
use bw_core::ports::{SwarmEvent, SwarmSession};
use bw_core::torrent::PieceSet;

use super::{MAX_STATS, Trial};
use crate::fakes::Access;

/// Where a job's bytes go: its files' parts, and its part store.
#[derive(Clone, Copy)]
pub(super) struct Places<'a> {
    pub parts: &'a [Option<PartHandle>],
    pub store: Option<PartHandle>,
}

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
        let none = PieceSet::empty(self.suite.piece_count());
        self.fetch_rest(session, Places { parts, store }, none).await
    }

    /// As [`Trial::fetch_all`], for a session that reported `verified`
    /// already; those are among the pieces it gives.
    pub(super) async fn fetch_rest(
        &self,
        session: &mut dyn SwarmSession,
        places: Places<'_>,
        mut verified: PieceSet,
    ) -> PieceSet {
        let count = self.suite.piece_count();
        let mut durable = PieceSet::empty(count);
        for _ in 0..MAX_STATS * (2 + 8 * count as usize) {
            match session.next_event().await {
                SwarmEvent::Stats(_) => {}
                SwarmEvent::PieceVerified(piece) => {
                    assert!(verified.insert(piece), "piece {piece} verified twice")
                }
                SwarmEvent::Durable { pieces } => {
                    for piece in pieces {
                        let is_verified = verified.contains(piece);
                        assert!(
                            is_verified,
                            "piece {piece} was reported durable before it was verified"
                        );
                        self.is_durable(places, piece).await;
                        durable.insert(piece);
                    }
                }
                SwarmEvent::PieceFailed(piece) => {
                    assert!(
                        !verified.contains(piece),
                        "piece {piece} failed after it was verified"
                    )
                }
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

    /// Checks that each of `piece`'s bytes was written, and its last write
    /// followed by a flush of its part, before the piece was reported
    /// durable.
    async fn is_durable(&self, places: Places<'_>, piece: u32) {
        let accesses = self.storage.accesses();
        for (part, range) in self.places(places, piece).await {
            let is_write = |access: &Access| writes_to(access, part, &range);
            let Some(last) = accesses.iter().rposition(is_write) else {
                panic!("piece {piece} was reported durable before its bytes were written");
            };
            let is_flushed = accesses[last..].contains(&Access::Flush(part));
            assert!(
                is_flushed,
                "piece {piece} was reported durable before its bytes were flushed"
            );
        }
    }

    /// Where each byte of `piece` sits: its file's part, or its slot.
    async fn places(&self, places: Places<'_>, piece: u32) -> Vec<(PartHandle, Range<u64>)> {
        let Places { parts, store } = places;
        let torrent = self.suite.torrent();
        let mut found = Vec::new();
        let spans = torrent.spans_of_piece(u64::from(piece));
        let written = spans
            .into_iter()
            .filter(|span| torrent.files()[span.file].is_written());
        for span in written {
            let place = match (parts[span.file], store) {
                (Some(part), _) => Some((part, span.range.clone())),
                (None, Some(store)) => {
                    let slots = self.slots(store).await;
                    let placed = slots.place(torrent, u64::from(piece), &span);
                    placed.map(|range| (store, range))
                }
                (None, None) => None,
            };
            found.extend(place);
        }
        found
    }
}

fn writes_to(access: &Access, part: PartHandle, range: &Range<u64>) -> bool {
    let Access::Write(written_to, written) = access else {
        return false;
    };
    *written_to == part && written.start < range.end && range.start < written.end
}
