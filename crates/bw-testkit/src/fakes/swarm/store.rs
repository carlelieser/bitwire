//! The job's part store: its slots, read from the header once a session
//! has the torrent, and named there in §7.5's order, so a crash never
//! leaves a name for bytes that are not on disk.

use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StoreSlots, SwarmEvent};
use bw_core::torrent::{Metainfo, Naming, PartStoreLayout};
use bytes::Bytes;

use super::SlotNaming;
use super::session::FakeSession;

impl FakeSession {
    /// Reads the slots the part store's header names, the first time; a
    /// new store is given its empty header first.
    pub(super) async fn load_slots(&mut self, torrent: &Metainfo) -> Result<(), SwarmEvent> {
        let Some(store) = self.job.part_store.filter(|_| self.slots.is_none()) else {
            return Ok(());
        };
        let storage = &self.context.storage;
        let size = storage.size(&store).await.map_err(SwarmEvent::StorageFailed)?;
        let room = PartStoreLayout::of(torrent).header_len();
        let head = storage.read_at(&store, 0..size.min(room)).await;
        let head = head.map_err(SwarmEvent::StorageFailed)?;
        let slots = self.job.store_slots(torrent, &head, size);
        let slots = match slots.map_err(SwarmEvent::Failed)? {
            StoreSlots::Named(slots) => slots,
            StoreSlots::New(slots) => {
                let header = Bytes::from(slots.header());
                let written = storage.write_at(&store, 0, header).await;
                written.map_err(SwarmEvent::StorageFailed)?;
                storage.flush(&store).await.map_err(SwarmEvent::StorageFailed)?;
                slots
            }
        };
        self.slots = Some(slots);
        Ok(())
    }

    /// Flushes the bytes of `piece`'s slot, then writes the header's entry
    /// naming it and the count that takes it in, each flushed; only then
    /// may the piece be verified. A scripted fault names it early instead.
    pub(super) async fn name_slot(&mut self, piece: u32) -> Result<(), StorageError> {
        let Some(naming) = self.naming_of(piece) else {
            return Ok(());
        };
        let Some(store) = self.job.part_store else {
            return Ok(());
        };
        let storage = &self.context.storage;
        storage.flush(&store).await?;
        let entry = Bytes::copy_from_slice(&naming.entry.bytes);
        storage.write_at(&store, naming.entry.offset, entry).await?;
        storage.flush(&store).await?;
        let count = Bytes::copy_from_slice(&naming.count.bytes);
        storage.write_at(&store, naming.count.offset, count).await?;
        storage.flush(&store).await
    }

    /// The writes naming `piece`'s slot: taken from the table once, and
    /// kept with the fetch so a fault that names it twice writes the same.
    fn naming_of(&mut self, piece: u32) -> Option<Naming> {
        let fetch = self.in_flight.as_mut()?;
        if fetch.naming.is_none() {
            fetch.naming = self.slots.as_mut()?.name(u64::from(piece));
        }
        fetch.naming
    }

    /// Flushes every part the piece last reported verified was written
    /// to, then reports it durable; nothing while no piece waits.
    pub(super) async fn make_durable(&mut self, torrent: &Metainfo) -> Option<SwarmEvent> {
        let piece = self.durable_due?;
        let spans = torrent.spans_of_piece(u64::from(piece));
        let mut parts: Vec<PartHandle> = spans
            .iter()
            .map(|span| {
                self.job
                    .parts
                    .get(span.file)
                    .copied()
                    .flatten()
                    .or(self.job.part_store)
            })
            .collect::<Option<_>>()?;
        parts.dedup();
        for part in parts {
            if let Err(error) = self.context.storage.flush(&part).await {
                self.durable_due = None;
                self.has_failed = true;
                return Some(SwarmEvent::StorageFailed(error));
            }
        }
        self.durable_due = None;
        Some(SwarmEvent::Durable { pieces: vec![piece] })
    }

    pub(super) fn slot_naming(&self) -> SlotNaming {
        self.context.seeded.script.naming
    }
}
