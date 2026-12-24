//! The job's part store: its slots, read from the header once a session
//! has the torrent, and each named there in §7.5's order before its
//! piece's bytes enter it, so a crash never leaves bytes in a slot the
//! header does not name.

use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StoragePort, StoreSlots, SwarmEvent};
use bw_core::torrent::{HeaderWrite, Metainfo, Naming, PartStoreLayout};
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

    /// Writes the header's entry naming `piece`'s slot and the count that
    /// takes it in, each flushed, before any byte of the piece enters the
    /// slot.
    pub(super) async fn name_slot(&self, piece: u32) -> Result<(), StorageError> {
        let Some(naming) = self.naming_of(piece) else {
            return Ok(());
        };
        let Some(store) = self.job.part_store else {
            return Ok(());
        };
        let storage = &self.context.storage;
        if self.slot_naming() == SlotNaming::CountAhead {
            write_flushed(storage.as_ref(), store, &naming.count).await?;
        }
        write_flushed(storage.as_ref(), store, &naming.entry).await?;
        write_flushed(storage.as_ref(), store, &naming.count).await
    }

    /// The writes naming `piece`'s slot, kept with the fetch so a fault
    /// that names it twice writes the same.
    fn naming_of(&self, piece: u32) -> Option<Naming> {
        self.in_flight
            .as_ref()
            .filter(|fetch| fetch.piece == piece)?
            .naming
    }

    /// Flushes the part store, when it holds bytes of the piece last
    /// reported verified, then each other part holding them, once each,
    /// then reports it durable; nothing while no piece waits.
    pub(super) async fn make_durable(&mut self, torrent: &Metainfo) -> Option<SwarmEvent> {
        let piece = self.durable_due?;
        for part in self.parts_of(torrent, piece)? {
            if let Err(error) = self.context.storage.flush(&part).await {
                self.durable_due = None;
                self.has_failed = true;
                return Some(SwarmEvent::StorageFailed(error));
            }
        }
        self.durable_due = None;
        Some(SwarmEvent::Durable { pieces: vec![piece] })
    }

    /// The parts holding bytes of `piece`: the store first when it holds
    /// some, then the files' parts, each once.
    fn parts_of(&self, torrent: &Metainfo, piece: u32) -> Option<Vec<PartHandle>> {
        let spans = torrent.spans_of_piece(u64::from(piece));
        let files = spans
            .iter()
            .map(|span| self.job.parts.get(span.file).copied().flatten());
        let mut parts = Vec::new();
        for part in files {
            let part = part.or(self.job.part_store)?;
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        let store = self.job.part_store.filter(|store| parts.contains(store));
        parts.retain(|part| Some(*part) != store);
        Some(store.into_iter().chain(parts).collect())
    }

    pub(super) fn slot_naming(&self) -> SlotNaming {
        self.context.seeded.script.naming
    }
}

async fn write_flushed(
    storage: &dyn StoragePort,
    store: PartHandle,
    write: &HeaderWrite,
) -> Result<(), StorageError> {
    let bytes = Bytes::copy_from_slice(&write.bytes);
    storage.write_at(&store, write.offset, bytes).await?;
    storage.flush(&store).await
}
