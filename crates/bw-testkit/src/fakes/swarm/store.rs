//! The job's part store: its slots, read from the header once a session
//! has the torrent, and named there in §7.5's order, so a crash never
//! leaves a name for bytes that are not on disk.

use bw_core::ports::{StorageError, StorageErrorKind};
use bw_core::torrent::{Metainfo, PartStoreLayout, SlotTable};
use bytes::Bytes;

use super::session::FakeSession;

impl FakeSession {
    /// Reads the slots the part store's header names, the first time.
    pub(super) async fn load_slots(&mut self, torrent: &Metainfo) -> Result<(), StorageError> {
        let Some(store) = self.job.part_store.filter(|_| self.slots.is_none()) else {
            return Ok(());
        };
        let layout = PartStoreLayout::of(torrent);
        let header = self
            .context
            .storage
            .read_at(&store, 0..layout.header_len())
            .await?;
        let slots = SlotTable::read(layout, &header).map_err(|damage| StorageError {
            kind: StorageErrorKind::Other,
            operation: "read_at",
            path: None,
            message: damage.to_string(),
        })?;
        self.slots = Some(slots);
        Ok(())
    }

    /// Flushes the bytes of `piece`'s slot, then writes and flushes the
    /// header entry that names it; only then may the piece be verified.
    pub(super) async fn name_slot(&self, piece: u32) -> Result<(), StorageError> {
        let named = self
            .slots
            .as_ref()
            .and_then(|slots| slots.entry(u64::from(piece)));
        let (Some(store), Some((offset, entry))) = (self.job.part_store, named) else {
            return Ok(());
        };
        let storage = &self.context.storage;
        storage.flush(&store).await?;
        storage
            .write_at(&store, offset, Bytes::copy_from_slice(&entry))
            .await?;
        storage.flush(&store).await
    }
}
