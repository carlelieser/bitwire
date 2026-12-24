//! A part store on disk reopens through the read the port documents: its
//! first `min(size, room)` bytes, so a healthy store shorter than the
//! header's room is read whole, never past its end (A-92).

use std::sync::Arc;

use bw_adapter_fs::FsStorage;
use bw_core::ids::JobId;
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StoragePort, StoreSlots, SwarmJob};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout, PieceSet, SlotTable};
use bw_testkit::torrent::{TorrentBuilder, Version};
use bytes::Bytes;

/// Files a and b share piece 1, b and c piece 2, so the header's room
/// holds two entries; b is skipped.
fn torrent() -> Arc<Metainfo> {
    let builder = TorrentBuilder::new("t", Version::V1)
        .file(&["a"], vec![1; 20_000])
        .file(&["b"], vec![2; 20_000])
        .file(&["c"], vec![3; 20_000]);
    Arc::new(Metainfo::parse(&builder.build()).expect("parses"))
}

fn job(torrent: &Arc<Metainfo>, store: PartHandle) -> SwarmJob {
    SwarmJob {
        job: JobId::from_parts(1, 1),
        info_hashes: torrent.info_hashes(),
        torrent: Some(Arc::clone(torrent)),
        parts: vec![Some(PartHandle::new(91)), None, Some(PartHandle::new(92))],
        part_store: Some(store),
        priorities: vec![FilePriority::Normal, FilePriority::Skip, FilePriority::Normal],
        have: PieceSet::empty(u32::try_from(torrent.piece_count()).expect("few")),
        down: None,
        up: None,
        is_discovery_allowed: true,
    }
}

/// Writes `header` to a new store, then reopens it in a new adapter and
/// reads the slots as a session does at join.
async fn reopened(header: Vec<u8>) -> (StoreSlots, u64) {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("t.parts")).expect("absolute");
    let first = FsStorage::new();
    let store = first.prepare(&target, None, Preallocate::None).await;
    let store = store.expect("prepare");
    first
        .write_at(&store, 0, Bytes::from(header))
        .await
        .expect("write");
    first.flush(&store).await.expect("flush");
    first.close(store).await.expect("close");
    let storage = FsStorage::new();
    let store = storage.prepare(&target, None, Preallocate::None).await;
    let store = store.expect("reopen");
    let torrent = torrent();
    let size = storage.size(&store).await.expect("the store's size");
    let room = PartStoreLayout::of(&torrent).header_len();
    let head = storage.read_at(&store, 0..size.min(room)).await;
    let head = head.expect("a read within the store");
    let slots = job(&torrent, store).store_slots(&torrent, &head, size);
    (slots.expect("a store that fits"), size)
}

#[tokio::test]
async fn a_store_shorter_than_its_header_s_room_reopens_with_its_slots() {
    let layout = PartStoreLayout::of(&torrent());
    let empty = SlotTable::new(layout.clone());
    let mut one = SlotTable::new(layout.clone());
    one.take(1);
    for (case, table) in [("new", empty), ("one slot named", one)] {
        let (slots, size) = reopened(table.header()).await;
        assert!(size < layout.header_len(), "{case}: shorter than the room");
        assert_eq!(slots, StoreSlots::Named(table), "{case}");
    }
}
