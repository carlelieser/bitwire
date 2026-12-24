//! The fake swarm's part store across a crash: a slot whose name was not
//! yet flushed is free again, and its piece is fetched again (A-43).

use std::sync::Arc;

use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StoragePort, SwarmEvent, SwarmJob, SwarmPort as _, SwarmSession};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout, SlotTable};
use bw_testkit::fakes::{FakeSwarm, MemoryStorage, Script, WatchedStorage};
use bw_testkit::torrent::Version;
use bytes::Bytes;
use futures_util::FutureExt as _;

use crate::support::swarm::{PIECE, builder, contents, folder, job, pieces, prepare, storage};

const PRIORITIES: [FilePriority; 2] = [FilePriority::Skip, FilePriority::Normal];

/// Where the first file's bytes of piece 2, the one it shares with the
/// second, sit in that piece.
const SHARED: std::ops::Range<u64> = 2 * PIECE..40_000;

struct Run {
    swarm: FakeSwarm,
    torrent: Arc<Metainfo>,
    memory: Arc<MemoryStorage>,
    storage: Arc<WatchedStorage>,
}

impl Run {
    fn new() -> Self {
        let swarm = FakeSwarm::default();
        let torrent = swarm.seed(&builder(Version::V1).build(), &contents(), Script::default());
        let memory = storage();
        let storage = WatchedStorage::new(Arc::clone(&memory) as Arc<dyn StoragePort>);
        Self {
            swarm,
            torrent,
            memory,
            storage,
        }
    }

    async fn store(&self) -> PartHandle {
        let target = TargetPath::new(folder().join("t.parts")).expect("absolute");
        let store = self.storage.prepare(&target, None, Preallocate::None).await;
        store.expect("prepare the part store")
    }

    async fn join(&self, store: PartHandle) -> Box<dyn SwarmSession> {
        let parts = prepare(self.storage.as_ref(), &self.torrent, &PRIORITIES).await;
        let job = SwarmJob {
            part_store: Some(store),
            ..job(&self.torrent, &parts, PRIORITIES.to_vec())
        };
        let storage = Arc::clone(&self.storage) as Arc<dyn StoragePort>;
        self.swarm.join(job, storage).await.expect("join")
    }

    async fn slots(&self, store: PartHandle) -> SlotTable {
        let layout = PartStoreLayout::of(&self.torrent);
        let header = self.storage.read_at(&store, 0..layout.header_len()).await;
        SlotTable::read(layout, &header.expect("read the header")).expect("a header")
    }
}

async fn crash_before_naming(run: &Run) {
    let store = run.store().await;
    let layout = PartStoreLayout::of(&run.torrent);
    let header = SlotTable::new(layout.clone()).header();
    run.storage
        .write_at(&store, 0, Bytes::from(header))
        .await
        .expect("write the header");
    run.storage.flush(&store).await.expect("flush the header");
    run.storage.hold_below(store, layout.header_len());
    let mut session = run.join(store).await;
    assert!(
        session.next_event().now_or_never().is_none(),
        "the slot's name waits to be written"
    );
    drop(session);
    run.memory.crash();
    run.storage.release();
}

#[test]
fn a_crash_before_a_slot_is_named_frees_it_and_fetches_its_piece_again() {
    let run = Run::new();
    let checked = async {
        crash_before_naming(&run).await;
        let store = run.store().await;
        let slots = run.slots(store).await;
        assert_eq!(slots.taken(), 0, "a slot named before its name was flushed");
        let start = slots.layout().header_len();
        let length = SHARED.end - SHARED.start;
        let kept = run.storage.read_at(&store, start..start + length).await;
        let shared = &contents()[0][SHARED.start as usize..SHARED.end as usize];
        assert_eq!(
            kept.expect("the slot's bytes").as_ref(),
            shared,
            "the slot's bytes were not flushed before its name was written"
        );
        let mut session = run.join(store).await;
        let (seen, last) = pieces(session.as_mut());
        assert_eq!(
            (seen.as_slice(), last),
            (
                &[SwarmEvent::PieceVerified(2), SwarmEvent::PieceVerified(3)][..],
                SwarmEvent::Finished
            ),
            "piece 2 is fetched again"
        );
        assert_eq!(run.slots(store).await.slot(2), Some(start), "the freed slot");
    };
    checked.now_or_never().expect("the fake never waits");
}
