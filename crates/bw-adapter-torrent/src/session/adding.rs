//! Adding a torrent so that it is the caller's or no one's: a torrent the
//! caller stopped waiting for is removed again, whichever finished first,
//! libtorrent's add or the caller's wait.

use std::sync::{Arc, Mutex};

use super::{Core, Disks, SessionError, TorrentId, lock};
use crate::ffi;
use crate::host::{HostState, StorageKey, TorrentDisk};

/// One add: its torrent and what holds it.
pub(super) struct Adding {
    pub(super) key: StorageKey,
    pub(super) disk: Arc<TorrentDisk>,
    pub(super) core: Arc<Core>,
    pub(super) host: Arc<HostState>,
    pub(super) disks: Arc<Mutex<Disks>>,
}

/// Where an add stands, shared by its wait and its blocking call.
#[derive(Default)]
struct Outcome {
    is_abandoned: bool,
    is_delivered: bool,
    id: Option<TorrentId>,
}

impl Adding {
    /// Adds `request`; dropping the future before it returns removes the
    /// torrent, if libtorrent added it.
    pub(super) async fn run(self, request: ffi::AddTorrent) -> Result<TorrentId, SessionError> {
        if !self.host.expect(self.key, Arc::clone(&self.disk)) {
            return Err(SessionError("the torrent is added already".to_owned()));
        }
        let adding = Arc::new(self);
        let outcome = Arc::new(Mutex::new(Outcome::default()));
        let guard = Abandon {
            adding: Arc::clone(&adding),
            outcome: Arc::clone(&outcome),
        };
        let call = move || adding.add(&request, &outcome);
        let added = tokio::task::spawn_blocking(call).await;
        let added = added.map_err(|error| super::blocking_error(&error))?;
        lock(&guard.outcome).is_delivered = added.is_ok();
        added
    }

    /// The blocking call: adds the torrent, and keeps it unless its caller
    /// has gone.
    fn add(&self, request: &ffi::AddTorrent, outcome: &Mutex<Outcome>) -> Result<TorrentId, SessionError> {
        let added = self.core.session.add_torrent(request);
        if !added.error.is_empty() {
            self.host.forget(&self.key, &self.disk);
            return Err(SessionError(added.error));
        }
        let id = TorrentId(added.id);
        let mut outcome = lock(outcome);
        if outcome.is_abandoned {
            self.drop_torrent(id);
            return Err(SessionError("the add was abandoned".to_owned()));
        }
        outcome.id = Some(id);
        lock(&self.disks).insert(id, (self.key, Arc::clone(&self.disk)));
        Ok(id)
    }

    fn drop_torrent(&self, id: TorrentId) {
        lock(&self.disks).remove(&id);
        self.core.session.remove_torrent(id.0);
        self.host.forget(&self.key, &self.disk);
        self.disk.abort();
    }
}

/// Removes the torrent of an add whose caller stopped waiting.
struct Abandon {
    adding: Arc<Adding>,
    outcome: Arc<Mutex<Outcome>>,
}

impl Drop for Abandon {
    fn drop(&mut self) {
        let mut outcome = lock(&self.outcome);
        if outcome.is_delivered {
            return;
        }
        outcome.is_abandoned = true;
        if let Some(id) = outcome.id.take() {
            self.adding.drop_torrent(id);
        }
    }
}
