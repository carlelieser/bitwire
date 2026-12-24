//! A job's part store across crashes: created as far as a step, joined
//! with the fake swarm, and read back as a session reads it.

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

use super::swarm::{builder, contents, folder, job, prepare, storage};

const PRIORITIES: [FilePriority; 2] = [FilePriority::Skip, FilePriority::Normal];

pub struct Run {
    swarm: FakeSwarm,
    pub torrent: Arc<Metainfo>,
    pub memory: Arc<MemoryStorage>,
    pub storage: Arc<WatchedStorage>,
}

/// How far the core got in creating the store before a crash.
#[derive(Clone, Copy, Debug)]
pub enum Created {
    Opened,
    HeaderWritten,
    HeaderFlushed,
}

impl Run {
    pub fn new() -> Self {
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

    pub async fn store(&self) -> PartHandle {
        let target = TargetPath::new(folder().join("t.parts")).expect("absolute");
        let store = self.storage.prepare(&target, None, Preallocate::None).await;
        store.expect("prepare the part store")
    }

    /// Creates the store as the core does, as far as `created`.
    pub async fn create(&self, created: Created) -> PartHandle {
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

    pub async fn parts(&self) -> Vec<Option<PartHandle>> {
        prepare(self.storage.as_ref(), &self.torrent, &PRIORITIES).await
    }

    pub async fn join(&self, store: PartHandle, have: &[u32]) -> Box<dyn SwarmSession> {
        self.join_with(store, &self.parts().await, have).await
    }

    pub async fn join_with(
        &self,
        store: PartHandle,
        parts: &[Option<PartHandle>],
        have: &[u32],
    ) -> Box<dyn SwarmSession> {
        let mut job = SwarmJob {
            part_store: Some(store),
            ..job(&self.torrent, parts, PRIORITIES.to_vec())
        };
        for piece in have {
            job.have.insert(*piece);
        }
        let storage = Arc::clone(&self.storage) as Arc<dyn StoragePort>;
        self.swarm.join(job, storage).await.expect("join")
    }

    pub async fn slots(&self, store: PartHandle) -> SlotTable {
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

pub fn assert_internal(event: SwarmEvent, case: &str) {
    let SwarmEvent::Failed(ProtocolError::Failed(failure)) = event else {
        panic!("{case}: {event:?}, not a failure");
    };
    assert_eq!(
        (failure.kind, failure.retry),
        (JobErrorKind::Internal, Retry::Fatal),
        "{case}"
    );
}
