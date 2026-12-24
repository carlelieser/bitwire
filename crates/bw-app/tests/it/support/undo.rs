//! An engine whose removals can be undone within a window, as the undo
//! tests drive it.

use std::path::PathBuf;
use std::time::Duration;

use bw_app::{AddJob, Data, Settings};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Preallocate, StoragePort};
use bw_testkit::fakes::MemoryStorage;
use bytes::Bytes;

use super::{Fixture, GatedProtocol, Setup, URL, folder, settings};

pub const WINDOW: Duration = Duration::from_secs(60);

pub struct Undo {
    pub fixture: Fixture,
}

impl Undo {
    pub async fn start(protocol: GatedProtocol) -> Self {
        Self::start_with(Setup::default(), protocol).await
    }

    pub async fn start_with(setup: Setup, protocol: GatedProtocol) -> Self {
        let setup = Setup {
            settings: Settings {
                undo_window: WINDOW,
                ..settings()
            },
            ..setup
        };
        let fixture = Fixture::start_with(setup, protocol).await;
        Self { fixture }
    }

    pub async fn add(&self, queue: Option<QueueId>) -> JobId {
        let add = AddJob {
            input: Locator::parse(URL).expect("URL"),
            directory: None,
            queue,
        };
        self.fixture.engine.add(add).await.expect("add").id
    }

    pub async fn finished(&self) -> JobId {
        let id = self.add(None).await;
        self.fixture.wait_for_state(id, State::Complete).await;
        id
    }

    /// Removes the job and keeps it for Undo.
    pub async fn remove(&self, id: JobId, data: Data) -> bw_core::ids::RemovalId {
        let engine = &self.fixture.engine;
        let removed = engine.remove(id, data).await.expect("remove");
        let removed = removed.expect("the removal can be undone");
        engine.keep_for_undo(vec![removed]).expect("kept")
    }
}

pub fn path() -> PathBuf {
    folder().join("file.bin")
}

/// A finished file at `path()` that no job made.
pub async fn file_at_path(storage: &MemoryStorage, data: &'static [u8]) {
    let target = TargetPath::new(path()).expect("absolute");
    let part = storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 0, Bytes::from_static(data))
        .await
        .expect("write");
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
}
