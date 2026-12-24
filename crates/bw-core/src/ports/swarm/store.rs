//! Reading a job's part store at join (ARCHITECTURE §6.3, "Part store"):
//! the slots its header names, checked against the pieces the job holds.

use super::SwarmJob;
use crate::job::JobErrorKind;
use crate::ports::{AdapterFailure, ProtocolError, Retry};
use crate::torrent::{DamagedHeader, Metainfo, PartStoreLayout, SlotTable};

/// A job's part store as read at join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreSlots {
    /// The slots its header names.
    Named(SlotTable),
    /// It has no header yet and no piece of the job is verified, so it is
    /// new: the session writes `SlotTable::header` and flushes it before
    /// any slot.
    New(SlotTable),
}

impl SwarmJob {
    /// The slots of the part store whose first bytes, up to the header's
    /// room, are `head`, and which holds `size` bytes. A store that does
    /// not fit is damage to Bitwire's own records, refused as `internal`
    /// and never retried: a damaged header, no header while a piece is
    /// verified, or no named slot for a verified piece that has bytes of a
    /// file without a part.
    pub fn store_slots(
        &self,
        torrent: &Metainfo,
        head: &[u8],
        size: u64,
    ) -> Result<StoreSlots, ProtocolError> {
        self.read_store(torrent, head, size).map_err(|damage| {
            AdapterFailure::new(JobErrorKind::Internal, Retry::Fatal, damage.to_string()).into()
        })
    }

    fn read_store(&self, torrent: &Metainfo, head: &[u8], size: u64) -> Result<StoreSlots, DamagedHeader> {
        let layout = PartStoreLayout::of(torrent);
        let Some(slots) = SlotTable::read(layout.clone(), head, size)? else {
            if self.have.count() > 0 {
                return Err(DamagedHeader::Missing);
            }
            return Ok(StoreSlots::New(SlotTable::new(layout)));
        };
        let unnamed = self
            .have
            .iter()
            .find(|&piece| self.is_stored(torrent, piece) && !slots.is_named(u64::from(piece)));
        match unnamed {
            Some(piece) => Err(DamagedHeader::Unnamed(piece)),
            None => Ok(StoreSlots::Named(slots)),
        }
    }

    /// Whether some bytes of `piece` belong to a written file without a
    /// part, so they are in the part store.
    pub fn is_stored(&self, torrent: &Metainfo, piece: u32) -> bool {
        let spans = torrent.spans_of_piece(u64::from(piece));
        spans
            .iter()
            .any(|span| self.parts.get(span.file).is_none_or(Option::is_none))
    }
}
