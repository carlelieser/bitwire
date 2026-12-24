//! A torrent with two stored pieces. A slot is named when its piece is
//! first written (A-92): a stored piece whose peers stall holds its named
//! slot and blocks no other, so the next stored piece is named, verified,
//! and made durable while it waits. And bytes past the counted entries
//! are written over by the next entry, never read.

use std::sync::Arc;

use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StoragePort, SwarmEvent, SwarmJob, SwarmPort as _};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout, SlotTable};
use bw_testkit::fakes::{FakeSwarm, Script, WatchedStorage};
use bw_testkit::torrent::{TorrentBuilder, Version};
use bytes::Bytes;
use futures_util::FutureExt as _;

use crate::support::swarm::{PIECE, event, folder, job, prepare, storage};

/// Files a and b share piece 1, b and c piece 2; b is skipped, so both
/// pieces keep bytes in the store.
const PRIORITIES: [FilePriority; 3] = [FilePriority::Normal, FilePriority::Skip, FilePriority::Normal];

fn contents() -> Vec<Vec<u8>> {
    (0..3_u32)
        .map(|file| {
            (0..20_000_u32)
                .map(|index| ((index + file) % 241) as u8)
                .collect()
        })
        .collect()
}

/// A part store with its empty header, flushed, as the core creates it.
async fn new_store(storage: &dyn StoragePort, torrent: &Metainfo) -> PartHandle {
    let target = TargetPath::new(folder().join("t.parts")).expect("absolute");
    let prepared = storage.prepare(&target, None, Preallocate::None).await;
    let store = prepared.expect("prepare");
    let header = SlotTable::new(PartStoreLayout::of(torrent)).header();
    let written = storage.write_at(&store, 0, Bytes::from(header)).await;
    written.expect("write the header");
    storage.flush(&store).await.expect("flush the header");
    store
}

/// The torrent of three files, seeded so that the peers of `stalls`
/// stall.
fn seed(swarm: &FakeSwarm, stalls: Vec<u32>) -> Arc<Metainfo> {
    let [a, b, c] = <[Vec<u8>; 3]>::try_from(contents()).expect("three files");
    let builder = TorrentBuilder::new("t", Version::V1)
        .piece_length(PIECE)
        .file(&["a"], a)
        .file(&["b"], b)
        .file(&["c"], c);
    let script = Script {
        stalls,
        ..Script::default()
    };
    swarm.seed(&builder.build(), &contents(), script)
}

#[test]
fn a_stalled_piece_holds_its_slot_and_the_next_stored_piece_goes_durable() {
    let swarm = FakeSwarm::default();
    let torrent = seed(&swarm, vec![1]);
    let storage = WatchedStorage::new(storage() as Arc<dyn StoragePort>);
    let checked = async {
        let parts = prepare(storage.as_ref(), &torrent, &PRIORITIES).await;
        let store = new_store(storage.as_ref(), &torrent).await;
        let layout = PartStoreLayout::of(&torrent);
        let job = SwarmJob {
            part_store: Some(store),
            ..job(&torrent, &parts, PRIORITIES.to_vec())
        };
        let shared = Arc::clone(&storage) as Arc<dyn StoragePort>;
        let mut session = swarm.join(job, shared).await.expect("join");
        let durable = SwarmEvent::Durable { pieces: vec![2] };
        let is_durable = (0..100).any(|_| match event(session.as_mut()) {
            SwarmEvent::PieceVerified(1) | SwarmEvent::Finished => panic!("piece 1 stalls"),
            seen => seen == durable,
        });
        assert!(is_durable, "piece 2 waits on piece 1");
        let slots = slots(storage.as_ref(), store, &layout).await;
        let start = layout.header_len();
        assert_eq!(
            (slots.slot(1), slots.slot(2)),
            (Some(start), Some(start + PIECE)),
            "each slot named when its piece was first written"
        );
    };
    checked.now_or_never().expect("the fake never waits");
}

async fn slots(storage: &dyn StoragePort, store: PartHandle, layout: &PartStoreLayout) -> SlotTable {
    let size = storage.size(&store).await.expect("the store's size");
    let head = storage.read_at(&store, 0..size.min(layout.header_len())).await;
    let slots = SlotTable::read(layout.clone(), &head.expect("read the header"), size);
    slots.expect("a header that fits").expect("a header")
}

#[test]
fn a_stale_entry_past_the_count_is_written_over_by_the_next_slot_s() {
    let swarm = FakeSwarm::default();
    let torrent = seed(&swarm, Vec::new());
    let storage = WatchedStorage::new(storage() as Arc<dyn StoragePort>);
    let checked = async {
        let parts = prepare(storage.as_ref(), &torrent, &PRIORITIES).await;
        let store = new_store(storage.as_ref(), &torrent).await;
        let layout = PartStoreLayout::of(&torrent);
        let mut counted = SlotTable::new(layout.clone());
        counted.take(1);
        let mut header = counted.header();
        header.extend([1, 0, 0, 0]);
        let written = storage.write_at(&store, 0, Bytes::from(header)).await;
        written.expect("count piece 1's slot, with a stale entry for it after");
        storage.flush(&store).await.expect("flush the header");
        let job = SwarmJob {
            part_store: Some(store),
            ..job(&torrent, &parts, PRIORITIES.to_vec())
        };
        let shared = Arc::clone(&storage) as Arc<dyn StoragePort>;
        let mut session = swarm.join(job, shared).await.expect("join");
        let is_finished = (0..100).any(|_| event(session.as_mut()) == SwarmEvent::Finished);
        assert!(is_finished, "the session finishes");
        let slots = slots(storage.as_ref(), store, &layout).await;
        let start = layout.header_len();
        assert_eq!(
            (slots.taken(), slots.slot(1), slots.slot(2)),
            (2, Some(start), Some(start + PIECE)),
            "piece 2's entry written over the stale one"
        );
    };
    checked.now_or_never().expect("the fake never waits");
}
