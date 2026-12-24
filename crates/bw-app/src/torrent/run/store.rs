//! What an attempt checks before it joins (ARCHITECTURE §6.3, A-89): the
//! stored record against its torrent, and the part store against the
//! pieces the record holds. Damage to either is Bitwire's own, so it fails
//! the job `internal` here, and the swarm job is built only from what
//! passed.

use bw_core::job::JobErrorKind;
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{
    AdapterFailure, Beneath, Preallocate, Retry, StorageErrorKind, StoragePort, StoreSlots, SwarmJob,
};
use bw_core::torrent::{Metainfo, PartStoreLayout, SlotTable, TorrentProgress, TorrentRecord};
use bytes::Bytes;

use crate::actor::Halt;
use crate::halt::{protocol_failure, storage_halt};

/// Refuses a record that does not fit its torrent: a priority or a place
/// for other than every file, or verified pieces counted for another
/// piece count.
pub(super) fn check_record(
    record: &TorrentRecord,
    torrent: &Metainfo,
    progress: &TorrentProgress,
) -> Result<(), Halt> {
    let files = torrent.files().len();
    let fits = |count: usize| count == 0 || count == files;
    let pieces = u32::try_from(torrent.piece_count()).ok();
    let is_counted = Some(progress.have.len()) == pieces;
    if fits(record.priorities.len()) && fits(record.placed.len()) && is_counted {
        return Ok(());
    }
    Err(damaged("the torrent's record does not fit its torrent"))
}

/// Opens the part store `joining` needs at `target`, beneath the job's
/// folder as `beneath` names it: created with its
/// empty header made durable, or the one an earlier attempt or a crash
/// left, which is this job's own (A-92). Either way it is read as the
/// swarm will read it, so a store that cannot hold the pieces the record
/// calls verified fails the job before it joins.
pub(super) async fn open_store(
    storage: &dyn StoragePort,
    joining: &SwarmJob,
    (target, beneath): (&TargetPath, &Beneath),
) -> Result<PartHandle, Halt> {
    let torrent = joining
        .torrent
        .as_deref()
        .ok_or_else(|| damaged("no torrent to store"))?;
    let header = SlotTable::new(PartStoreLayout::of(torrent)).header();
    let store = match storage.create_part(target, Bytes::from(header)).await {
        Ok(store) => store,
        Err(error) if error.kind == StorageErrorKind::AlreadyExists => storage
            .prepare_beneath(beneath, None, Preallocate::None)
            .await
            .map_err(storage_halt)?,
        Err(error) => return Err(storage_halt(error)),
    };
    match read_store(storage, joining, torrent, store).await {
        Ok(()) => Ok(store),
        Err(halt) => {
            drop(storage.close(store).await);
            Err(halt)
        }
    }
}

/// Reads the store's header through its size and checks it; a store too
/// short for a header while nothing is verified, as a crash during its
/// creation leaves, gets its empty header again.
async fn read_store(
    storage: &dyn StoragePort,
    joining: &SwarmJob,
    torrent: &Metainfo,
    store: PartHandle,
) -> Result<(), Halt> {
    let size = storage.size(&store).await.map_err(storage_halt)?;
    let room = PartStoreLayout::of(torrent).header_len();
    let head = storage
        .read_at(&store, 0..size.min(room))
        .await
        .map_err(storage_halt)?;
    match joining
        .store_slots(torrent, &head, size)
        .map_err(protocol_failure)?
    {
        StoreSlots::Named(_) => Ok(()),
        StoreSlots::New(slots) => {
            let header = Bytes::from(slots.header());
            storage.write_at(&store, 0, header).await.map_err(storage_halt)?;
            storage.flush(&store).await.map_err(storage_halt)
        }
    }
}

fn damaged(message: &str) -> Halt {
    Halt::from(AdapterFailure::new(JobErrorKind::Internal, Retry::Fatal, message))
}
