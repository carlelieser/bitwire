//! The fake swarm's part store across a crash: a slot whose name was not
//! yet flushed is free again, and its piece is fetched again (A-43); a
//! store cut short in its creation is new or damaged, never anything else
//! (A-89); and a header that lost a verified piece fails as `internal`.

use std::sync::Arc;

use bw_core::job::JobErrorKind;
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{
    Preallocate, ProtocolError, Retry, StoragePort, SwarmEvent, SwarmJob, SwarmPort as _, SwarmSession,
};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout, SlotTable};
use bw_testkit::fakes::{FakeSwarm, MemoryStorage, Script, WatchedStorage};
use bw_testkit::torrent::Version;
use bytes::Bytes;
use futures_util::FutureExt as _;

use crate::support::swarm::{PIECE, builder, contents, event, folder, job, pieces, prepare, storage};

const PRIORITIES: [FilePriority; 2] = [FilePriority::Skip, FilePriority::Normal];

/// Where the first file's bytes of piece 2, the one it shares with the
/// second, sit in that piece.
const SHARED: std::ops::Range<u64> = 2 * PIECE..40_000;

/// The header's prefix: below it sits the count, at it slot 0's entry.
const PREFIX: u64 = 10;

struct Run {
    swarm: FakeSwarm,
    torrent: Arc<Metainfo>,
    memory: Arc<MemoryStorage>,
    storage: Arc<WatchedStorage>,
}

/// How far the core got in creating the store before a crash.
#[derive(Clone, Copy, Debug)]
enum Created {
    Opened,
    HeaderWritten,
    HeaderFlushed,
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

    /// Creates the store as the core does, as far as `created`.
    async fn create(&self, created: Created) -> PartHandle {
        let store = self.store().await;
        if matches!(created, Created::Opened) {
            return store;
        }
        let header = SlotTable::new(PartStoreLayout::of(&self.torrent)).header();
        let written = self.storage.write_at(&store, 0, Bytes::from(header)).await;
        written.expect("write the header");
        if matches!(created, Created::HeaderFlushed) {
            self.storage.flush(&store).await.expect("flush the header");
        }
        store
    }

    async fn join(&self, store: PartHandle, have: &[u32]) -> Box<dyn SwarmSession> {
        let parts = prepare(self.storage.as_ref(), &self.torrent, &PRIORITIES).await;
        let mut job = SwarmJob {
            part_store: Some(store),
            ..job(&self.torrent, &parts, PRIORITIES.to_vec())
        };
        for piece in have {
            job.have.insert(*piece);
        }
        let storage = Arc::clone(&self.storage) as Arc<dyn StoragePort>;
        self.swarm.join(job, storage).await.expect("join")
    }

    async fn slots(&self, store: PartHandle) -> SlotTable {
        let layout = PartStoreLayout::of(&self.torrent);
        let size = self.storage.size(&store).await.expect("the store's size");
        let head = self
            .storage
            .read_at(&store, 0..size.min(layout.header_len()))
            .await;
        let read = SlotTable::read(layout, &head.expect("read the header"), size);
        read.expect("a header that fits").expect("a header")
    }
}

fn assert_internal(event: SwarmEvent, case: &str) {
    let SwarmEvent::Failed(ProtocolError::Failed(failure)) = event else {
        panic!("{case}: {event:?}, not a failure");
    };
    assert_eq!(
        (failure.kind, failure.retry),
        (JobErrorKind::Internal, Retry::Fatal),
        "{case}"
    );
}

/// Where a crash stops the naming of piece 2's slot: writes to the store
/// that start below `below` wait, and with `is_written` the first of them
/// lands and the flush after it waits instead.
#[derive(Clone, Copy, Debug)]
struct Window {
    below: u64,
    is_written: bool,
}

async fn crash_while_naming(run: &Run, window: Window) {
    let store = run.create(Created::HeaderFlushed).await;
    run.storage.hold_below(store, window.below);
    let mut session = run.join(store, &[]).await;
    assert!(
        session.next_event().now_or_never().is_none(),
        "the slot's name waits to be written"
    );
    if window.is_written {
        run.storage.hold_flushes(store);
        assert!(
            session.next_event().now_or_never().is_none(),
            "the slot's name waits to be flushed"
        );
    }
    drop(session);
    run.memory.crash();
    run.storage.release();
}

#[test]
fn a_crash_before_a_slot_is_named_frees_it_and_fetches_its_piece_again() {
    let header = PartStoreLayout::of(&Run::new().torrent).header_len();
    let windows = [
        Window {
            below: header,
            is_written: false,
        },
        Window {
            below: header,
            is_written: true,
        },
        Window {
            below: PREFIX,
            is_written: false,
        },
        Window {
            below: PREFIX,
            is_written: true,
        },
    ];
    for window in windows {
        let run = Run::new();
        let checked = refetches_after(&run, window);
        checked.now_or_never().expect("the fake never waits");
    }
}

/// After a crash in `window`, the slot is unnamed but its bytes were
/// flushed, and piece 2 is fetched again into the freed slot.
async fn refetches_after(run: &Run, window: Window) {
    crash_while_naming(run, window).await;
    let store = run.store().await;
    let slots = run.slots(store).await;
    let case = format!("{window:?}");
    assert_eq!(
        slots.taken(),
        0,
        "{case}: a slot named before its name was flushed"
    );
    let start = slots.layout().header_len();
    let length = SHARED.end - SHARED.start;
    let kept = run.storage.read_at(&store, start..start + length).await;
    let shared = &contents()[0][SHARED.start as usize..SHARED.end as usize];
    assert_eq!(
        kept.expect("the slot's bytes").as_ref(),
        shared,
        "{case}: the slot's bytes were not flushed before its name was written"
    );
    let mut session = run.join(store, &[]).await;
    let (seen, last) = pieces(session.as_mut());
    let fetched = [SwarmEvent::PieceVerified(2), SwarmEvent::PieceVerified(3)];
    assert_eq!(
        (seen.as_slice(), last),
        (&fetched[..], SwarmEvent::Finished),
        "{case}: piece 2 is fetched again"
    );
    assert_eq!(
        run.slots(store).await.slot(2),
        Some(start),
        "{case}: the freed slot"
    );
}

#[test]
fn a_store_cut_short_in_its_creation_is_new_or_internal() {
    for created in [Created::Opened, Created::HeaderWritten, Created::HeaderFlushed] {
        for have in [&[][..], &[2]] {
            let run = Run::new();
            let checked = async {
                run.create(created).await;
                run.memory.crash();
                let store = run.store().await;
                let mut session = run.join(store, have).await;
                let case = format!("{created:?} with {have:?} verified");
                if have.is_empty() {
                    let (seen, last) = pieces(session.as_mut());
                    assert_eq!(seen.len(), 2, "{case}: fetched as new");
                    assert_eq!(last, SwarmEvent::Finished, "{case}");
                } else {
                    assert_internal(event(session.as_mut()), &case);
                }
            };
            checked.now_or_never().expect("the fake never waits");
        }
    }
}

#[test]
fn a_header_that_lost_a_verified_piece_fails_as_internal() {
    let run = Run::new();
    let checked = async {
        let store = run.create(Created::HeaderFlushed).await;
        let mut session = run.join(store, &[]).await;
        let (seen, _) = pieces(session.as_mut());
        assert!(seen.contains(&SwarmEvent::PieceVerified(2)), "piece 2 fetched");
        session.leave().await.expect("leave");
        let unnamed = run.storage.write_at(&store, 6, Bytes::from_static(&[0; 4])).await;
        unnamed.expect("zero the count");
        let mut session = run.join(store, &[2, 3]).await;
        assert_internal(event(session.as_mut()), "piece 2 has no slot");
    };
    checked.now_or_never().expect("the fake never waits");
}
