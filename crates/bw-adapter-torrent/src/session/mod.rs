mod adding;
mod alert;
mod fetched;
#[cfg(feature = "test-support")]
mod inspect;
mod request;
mod settings;
mod stats;
mod torrents;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bw_core::ports::{ClockPort, StorageError};
use cxx::UniquePtr;
use tokio::runtime::Handle;
use tokio::sync::{Notify, watch};
use tokio::time::Instant;

pub use alert::{Alert, Stats};
#[cfg(feature = "test-support")]
pub use inspect::Discovery;
pub use settings::Settings;
pub use torrents::{AddMagnet, AddTorrent};

use crate::ffi;
use crate::host::{Host, HostState, StorageKey, TorrentDisk};
use alert::alert;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TorrentId(pub(super) u32);

#[derive(Debug, PartialEq, Eq)]
pub struct SessionError(pub String);

pub(super) struct Core {
    pub(super) session: UniquePtr<ffi::Session>,
    ended: Arc<watch::Sender<bool>>,
}

impl Drop for Core {
    /// Joins the network thread on a thread of its own: libtorrent's shutdown
    /// waits for disk jobs on the runtime, and an ending runtime runs no new
    /// blocking task.
    fn drop(&mut self) {
        let session = std::mem::replace(&mut self.session, UniquePtr::null());
        let ended = Arc::clone(&self.ended);
        let join = move || {
            if !session.is_null() {
                drop(ffi::shutdown(session));
            }
            ended.send_replace(true);
        };
        let spawned = std::thread::Builder::new()
            .name("bw-torrent-end".to_owned())
            .spawn(join);
        if let Err(error) = spawned {
            // No thread to spare: end it here, which may wait.
            drop(error);
        }
    }
}

pub(super) type Disks = HashMap<TorrentId, (StorageKey, Arc<TorrentDisk>)>;

pub struct Session {
    core: Option<Arc<Core>>,
    host: Arc<HostState>,
    wake: Arc<Notify>,
    max_held_reads: usize,
    disks: Arc<Mutex<Disks>>,
    tick: Duration,
    next_tick: Mutex<Instant>,
    ended: Arc<watch::Sender<bool>>,
    reported: Mutex<fetched::Reported>,
    stats: stats::Repeat,
}

pub(super) fn blocking_error(error: &tokio::task::JoinError) -> SessionError {
    SessionError(format!("the session's call did not finish: {error}"))
}

impl Session {
    pub async fn start(settings: &Settings, clock: Arc<dyn ClockPort>) -> Result<Self, SessionError> {
        let runtime = Handle::current();
        let wake = Arc::new(Notify::new());
        let host = HostState::new(runtime, Arc::clone(&wake));
        let config = settings.config();
        let shared = Arc::clone(&host);
        let ended = Arc::new(watch::Sender::new(false));
        let ending = Arc::clone(&ended);
        let core = tokio::task::spawn_blocking(move || {
            let mut error = String::new();
            let session = ffi::start_session(&config, Box::new(Host(shared)), &mut error);
            if session.is_null() {
                ending.send_replace(true);
                return Err(SessionError(error));
            }
            Ok(Core {
                session,
                ended: ending,
            })
        })
        .await
        .map_err(|error| blocking_error(&error))??;
        Ok(Self {
            core: Some(Arc::new(core)),
            host,
            wake,
            disks: Arc::new(Mutex::new(HashMap::new())),
            tick: settings.tick,
            max_held_reads: settings.max_held_reads,
            next_tick: Mutex::new(Instant::now() + settings.tick),
            ended,
            reported: Mutex::default(),
            stats: stats::Repeat::new(clock),
        })
    }

    pub fn ended(&self) -> watch::Receiver<bool> {
        self.ended.subscribe()
    }

    pub(super) fn core(&self) -> &Arc<Core> {
        // Only `shutdown` and `drop` take it, and both own `self`.
        self.core
            .as_ref()
            .unwrap_or_else(|| unreachable!("a session has its core until it ends"))
    }

    pub(super) async fn blocking<T: Send + 'static>(
        &self,
        call: impl FnOnce(&ffi::Session) -> T + Send + 'static,
    ) -> Result<T, SessionError> {
        let core = Arc::clone(self.core());
        tokio::task::spawn_blocking(move || call(&core.session))
            .await
            .map_err(|error| blocking_error(&error))
    }

    pub async fn listen_port(&self) -> Result<u16, SessionError> {
        self.blocking(ffi::Session::listen_port).await
    }

    pub(super) fn lock_disks(&self) -> std::sync::MutexGuard<'_, Disks> {
        lock(&self.disks)
    }

    pub(super) fn disk(&self, id: TorrentId) -> Option<Arc<TorrentDisk>> {
        self.lock_disks().get(&id).map(|(_, disk)| Arc::clone(disk))
    }

    pub fn storage_failure(&self, id: TorrentId) -> Option<StorageError> {
        self.disk(id).and_then(|disk| disk.failure())
    }

    /// Cancel-safe: a wake-up or tick that comes while nobody waits is kept
    /// for the next call.
    pub async fn alerts(&self) -> Vec<Alert> {
        loop {
            let mut alerts: Vec<Alert> = self
                .core()
                .session
                .pop_alerts()
                .into_iter()
                .filter_map(alert)
                .collect();
            self.report_metadata(&mut alerts);
            self.stats_round(&mut alerts);
            let next_tick = *lock(&self.next_tick);
            if Instant::now() >= next_tick {
                *lock(&self.next_tick) = Instant::now() + self.tick;
                alerts.push(Alert::Tick);
            }
            if !alerts.is_empty() {
                return alerts;
            }
            tokio::select! {
                () = self.wake.notified() => {}
                () = tokio::time::sleep_until(next_tick) => {}
                () = self.stats.due() => {}
            }
        }
    }

    fn stats_round(&self, alerts: &mut Vec<Alert>) {
        let ids: Vec<TorrentId> = {
            let disks = self.lock_disks();
            self.stats.keep(alerts, |id| disks.contains_key(&id));
            disks.keys().copied().collect()
        };
        if let Some(round) = self.stats.round(ids) {
            self.core().session.post_updates();
            alerts.extend(round);
        }
    }

    /// Alerts and storage failures share the wake-up `alerts` waits on.
    pub async fn woken(&self) {
        self.wake.notified().await;
    }

    pub async fn have_pieces(&self, id: TorrentId) -> Result<Vec<u8>, SessionError> {
        self.blocking(move |session| session.have_pieces(id.0).into_iter().collect())
            .await
    }

    pub async fn metadata(&self, id: TorrentId) -> Result<Vec<u8>, SessionError> {
        self.blocking(move |session| session.metadata(id.0).into_iter().collect())
            .await
    }

    pub async fn shutdown(mut self) -> Vec<(TorrentId, StorageError)> {
        let ids: Vec<_> = self.lock_disks().keys().copied().collect();
        let mut failures = Vec::new();
        for id in ids {
            if let Err(error) = self.remove(id).await {
                failures.push((id, error));
            }
        }
        let mut ended = self.ended();
        drop(self.core.take());
        // The sender lives in `self`, so the wait ends only by the value.
        let _ = ended.wait_for(|is_ended| *is_ended).await;
        failures
    }
}

impl Drop for Session {
    /// Waits for nothing: every disk job fails at once.
    fn drop(&mut self) {
        for (_, (key, disk)) in self.lock_disks().drain() {
            self.host.forget(&key, &disk);
            disk.abort();
        }
        drop(self.core.take());
    }
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // No change behind these locks is left half done by a panic.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
