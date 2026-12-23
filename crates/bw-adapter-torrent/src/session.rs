//! One libtorrent session, over the bridge. Calls that wait for libtorrent's
//! network thread run on the blocking pool, so none holds up the engine's
//! runtime; ending a session waits for that thread to end.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StoragePort};
use bw_core::torrent::limits::{DECODE, MAX_METAINFO_BYTES, MAX_PIECES};
use bw_core::torrent::{FilePriority, InfoHashes, Metainfo, PieceSet};
use cxx::UniquePtr;
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::disk::{Layout, Target};
use crate::ffi;
use crate::host::{Host, HostState, StorageKey, TorrentDisk};

/// How a session reaches peers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Where it listens; port 0 lets the system pick.
    pub listen: Vec<SocketAddr>,
    /// The interface outgoing connections are bound to (F-2.10 "Binding");
    /// `None` is any. Kept for the binding feature, which no caller sets yet.
    pub outgoing_interface: Option<String>,
    pub is_dht: bool,
    pub is_lsd: bool,
    pub is_utp: bool,
    pub is_tcp: bool,
    pub connections_limit: u32,
    /// Alerts libtorrent holds before it drops some; the session then
    /// derives what it lost from libtorrent's state.
    pub alert_queue_size: u32,
    /// Bytes written but not yet on disk, above which peers wait.
    pub max_queued_disk_bytes: u32,
    /// How often `alerts` reports a tick, whether or not libtorrent posted
    /// anything: the pace of stats, and what bounds every wait.
    pub tick: Duration,
}

/// What a session tells peers it is: no version, so a peer cannot pick
/// out Bitwire's release (FEATURES F-2.10 "Peer identity").
pub const PEER_FINGERPRINT: &str = "-BW0000-";
pub const USER_AGENT: &str = "Bitwire";

impl Settings {
    /// One address of this machine, no discovery: peers come only from
    /// the caller.
    pub fn loopback() -> Self {
        Self {
            listen: vec![SocketAddr::from(([127, 0, 0, 1], 0))],
            outgoing_interface: None,
            is_dht: false,
            is_lsd: false,
            is_utp: true,
            is_tcp: true,
            connections_limit: 200,
            alert_queue_size: 4096,
            max_queued_disk_bytes: 4 * 1024 * 1024,
            tick: Duration::from_millis(100),
        }
    }

    fn config(&self) -> ffi::SessionConfig {
        let listen = self
            .listen
            .iter()
            .map(|address| match address {
                SocketAddr::V4(v4) => format!("{}:{}", v4.ip(), v4.port()),
                SocketAddr::V6(v6) => format!("[{}]:{}", v6.ip(), v6.port()),
            })
            .collect::<Vec<_>>()
            .join(",");
        let clamp = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
        ffi::SessionConfig {
            listen_interfaces: listen,
            outgoing_interfaces: self.outgoing_interface.clone().unwrap_or_default(),
            peer_fingerprint: PEER_FINGERPRINT.to_owned(),
            user_agent: USER_AGENT.to_owned(),
            is_dht: self.is_dht,
            is_lsd: self.is_lsd,
            is_utp: self.is_utp,
            is_tcp: self.is_tcp,
            connections_limit: clamp(self.connections_limit),
            alert_queue_size: clamp(self.alert_queue_size),
            max_queued_disk_bytes: clamp(self.max_queued_disk_bytes),
            max_torrent_bytes: clamp(u32::try_from(MAX_METAINFO_BYTES).unwrap_or(u32::MAX)),
            max_pieces: clamp(u32::try_from(MAX_PIECES).unwrap_or(u32::MAX)),
            max_decode_depth: clamp(u32::try_from(DECODE.max_depth).unwrap_or(u32::MAX)),
            // libtorrent counts a dictionary's keys as tokens too.
            max_decode_tokens: clamp(u32::try_from(DECODE.max_values.saturating_mul(2)).unwrap_or(u32::MAX)),
        }
    }
}

/// A torrent's id in its session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TorrentId(u32);

/// What to add. libtorrent is given the torrent's info dictionary and v2
/// piece layers alone, so no tracker or web seed reaches it.
pub struct AddTorrent<'a> {
    pub metainfo: &'a Metainfo,
    /// The part of each file, in the torrent's order, as `SwarmJob::parts`.
    pub parts: &'a [Option<PartHandle>],
    pub priorities: &'a [FilePriority],
    pub have: &'a PieceSet,
    pub peers: &'a [SocketAddr],
    pub storage: Arc<dyn StoragePort>,
}

/// What a session reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alert {
    Metadata(TorrentId),
    PieceFinished(TorrentId, u32),
    HashFailed(TorrentId, u32),
    Stats(TorrentId, Stats),
    /// libtorrent stopped the torrent; a storage failure is told by
    /// `Session::storage_failure` with the core's own error.
    Error(TorrentId, String),
    /// Alerts were lost: what they said must be read from the state.
    Dropped,
    /// A tick of the session's own clock (`Settings::tick`).
    Tick,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub downloaded: u64,
    pub uploaded: u64,
    pub download_rate: u64,
    pub upload_rate: u64,
    pub peers: u32,
    pub seeds: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SessionError(pub String);

struct Core(UniquePtr<ffi::Session>);

impl Drop for Core {
    /// Stops the session and waits for its network thread, which may take
    /// as long as libtorrent's own shutdown: run it on the blocking pool.
    fn drop(&mut self) {
        let session = std::mem::replace(&mut self.0, UniquePtr::null());
        if !session.is_null() {
            drop(ffi::shutdown(session));
        }
    }
}

/// A started libtorrent session.
pub struct Session {
    core: Option<Arc<Core>>,
    host: Arc<HostState>,
    wake: Arc<Notify>,
    disks: Mutex<HashMap<TorrentId, (StorageKey, Arc<TorrentDisk>)>>,
    tick: Duration,
    next_tick: Mutex<Instant>,
}

fn blocking_error(error: &tokio::task::JoinError) -> SessionError {
    SessionError(format!("the session's call did not finish: {error}"))
}

impl Session {
    /// Starts a session and binds its listen sockets.
    pub async fn start(settings: &Settings) -> Result<Self, SessionError> {
        let runtime = Handle::current();
        let wake = Arc::new(Notify::new());
        let host = HostState::new(runtime, Arc::clone(&wake));
        let config = settings.config();
        let shared = Arc::clone(&host);
        let core = tokio::task::spawn_blocking(move || {
            let mut error = String::new();
            let session = ffi::start_session(&config, Box::new(Host(shared)), &mut error);
            if session.is_null() {
                Err(SessionError(error))
            } else {
                Ok(Core(session))
            }
        })
        .await
        .map_err(|error| blocking_error(&error))??;
        Ok(Self {
            core: Some(Arc::new(core)),
            host,
            wake,
            disks: Mutex::new(HashMap::new()),
            tick: settings.tick,
            next_tick: Mutex::new(Instant::now() + settings.tick),
        })
    }

    fn core(&self) -> &Arc<Core> {
        // Only `shutdown` and `drop` take it, and both own `self`.
        self.core
            .as_ref()
            .unwrap_or_else(|| unreachable!("a session has its core until it ends"))
    }

    async fn blocking<T: Send + 'static>(
        &self,
        call: impl FnOnce(&ffi::Session) -> T + Send + 'static,
    ) -> Result<T, SessionError> {
        let core = Arc::clone(self.core());
        tokio::task::spawn_blocking(move || call(&core.0))
            .await
            .map_err(|error| blocking_error(&error))
    }

    /// Where the session listens, once bound.
    pub async fn listen_port(&self) -> Result<u16, SessionError> {
        self.blocking(ffi::Session::listen_port).await
    }

    /// Adds a torrent whose metadata is known; every byte goes through
    /// `torrent.storage`, in `torrent.parts`.
    pub async fn add(&self, torrent: AddTorrent<'_>) -> Result<TorrentId, SessionError> {
        let metainfo = torrent.metainfo;
        let targets = targets(metainfo, torrent.parts);
        let layout = Layout::of_torrent(metainfo, &targets)
            .ok_or_else(|| SessionError("a part for each file is needed".to_owned()))?;
        let request = ffi::AddTorrent {
            torrent: crate::torrent_file::of(metainfo),
            v1: Vec::new(),
            v2: Vec::new(),
            have: bitfield(torrent.have, metainfo.piece_count()),
            priorities: priorities(metainfo, torrent.priorities),
            peers: endpoints(torrent.peers),
            is_private: metainfo.is_private(),
        };
        let disk = TorrentDisk::new(Some(layout), torrent.storage, Arc::clone(&self.wake));
        self.add_request(storage_key(metainfo.info_hashes()), disk, request)
            .await
    }

    /// Joins the swarm of `info_hashes` for its metadata only: no piece is
    /// fetched, and the torrent pauses once it has it.
    pub async fn add_magnet(
        &self,
        info_hashes: InfoHashes,
        peers: &[SocketAddr],
        storage: Arc<dyn StoragePort>,
    ) -> Result<TorrentId, SessionError> {
        let request = ffi::AddTorrent {
            torrent: Vec::new(),
            v1: info_hashes.v1().map(|v1| v1.to_vec()).unwrap_or_default(),
            v2: info_hashes.v2().map(|v2| v2.to_vec()).unwrap_or_default(),
            have: Vec::new(),
            priorities: Vec::new(),
            peers: endpoints(peers),
            is_private: false,
        };
        let disk = TorrentDisk::new(None, storage, Arc::clone(&self.wake));
        self.add_request(storage_key(info_hashes), disk, request).await
    }

    async fn add_request(
        &self,
        key: StorageKey,
        disk: TorrentDisk,
        request: ffi::AddTorrent,
    ) -> Result<TorrentId, SessionError> {
        let disk = Arc::new(disk);
        self.host.expect(key, Arc::clone(&disk));
        let added = self.blocking(move |session| session.add_torrent(&request)).await;
        let added = match added {
            Ok(added) if added.error.is_empty() => added,
            Ok(added) => {
                self.host.forget(&key);
                return Err(SessionError(added.error));
            }
            Err(error) => {
                self.host.forget(&key);
                return Err(error);
            }
        };
        let id = TorrentId(added.id);
        self.lock_disks().insert(id, (key, disk));
        Ok(id)
    }

    fn lock_disks(&self) -> std::sync::MutexGuard<'_, HashMap<TorrentId, (StorageKey, Arc<TorrentDisk>)>> {
        lock(&self.disks)
    }

    fn disk(&self, id: TorrentId) -> Option<Arc<TorrentDisk>> {
        self.lock_disks().get(&id).map(|(_, disk)| Arc::clone(disk))
    }

    /// Removes a torrent and waits until its disk jobs are done and its
    /// parts flushed.
    pub async fn remove(&self, id: TorrentId) {
        let removed = self.lock_disks().remove(&id);
        self.core().0.remove_torrent(id.0);
        if let Some((key, disk)) = removed {
            self.host.forget(&key);
            disk.close().await;
        }
    }

    /// Rates in bytes per second; `None` is unlimited and `Some(0)` stops
    /// that direction altogether, which libtorrent's own limits cannot.
    pub fn set_rates(&self, id: TorrentId, down: Option<u64>, up: Option<u64>) {
        let limit = |rate: Option<u64>| match rate {
            None | Some(0) => -1,
            Some(rate) => i32::try_from(rate).unwrap_or(i32::MAX),
        };
        let limits = ffi::Limits {
            download: limit(down),
            upload: limit(up),
            is_download_off: down == Some(0),
        };
        if let Some(disk) = self.disk(id) {
            disk.set_uploading(up != Some(0));
        }
        self.core().0.set_limits(id.0, &limits);
    }

    pub fn set_priorities(&self, id: TorrentId, metainfo: &Metainfo, list: &[FilePriority]) {
        self.core().0.set_priorities(id.0, &priorities(metainfo, list));
    }

    /// Connects to peers the engine found (bounded by the caller).
    pub fn add_peers(&self, id: TorrentId, peers: &[SocketAddr]) {
        self.core().0.connect_peers(id.0, &endpoints(peers));
    }

    /// Asks for a `Stats` alert per torrent whose counts changed.
    pub fn post_updates(&self) {
        self.core().0.post_updates();
    }

    /// The first write or read through `id`'s storage that failed.
    pub fn storage_failure(&self, id: TorrentId) -> Option<StorageError> {
        self.disk(id).and_then(|disk| disk.failure())
    }

    /// The alerts waiting, once there is one, and a `Tick` whenever one is
    /// due. Cancel-safe: a wake-up that comes while nobody waits is kept
    /// for the next call, and so is a tick.
    pub async fn alerts(&self) -> Vec<Alert> {
        loop {
            let mut alerts: Vec<Alert> = self.core().0.pop_alerts().into_iter().filter_map(alert).collect();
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
            }
        }
    }

    /// Whether a storage failure came in; alerts and failures share the
    /// wake-up `alerts` waits on.
    pub async fn woken(&self) {
        self.wake.notified().await;
    }

    /// The pieces libtorrent holds, as a BEP 3 bitfield.
    pub async fn have_pieces(&self, id: TorrentId) -> Result<Vec<u8>, SessionError> {
        self.blocking(move |session| session.have_pieces(id.0).into_iter().collect())
            .await
    }

    /// The info dictionary, once known.
    pub async fn metadata(&self, id: TorrentId) -> Result<Vec<u8>, SessionError> {
        self.blocking(move |session| session.metadata(id.0).into_iter().collect())
            .await
    }

    /// Ends the session: every peer is disconnected, and this returns once
    /// libtorrent's network thread and every disk worker have ended.
    pub async fn shutdown(mut self) {
        let disks: Vec<_> = self.lock_disks().drain().map(|(_, (_, disk))| disk).collect();
        if let Some(core) = self.core.take() {
            // The network thread is joined in `Core`'s drop.
            let _ = tokio::task::spawn_blocking(move || drop(core)).await;
        }
        for disk in disks {
            disk.close().await;
        }
    }
}

impl Drop for Session {
    /// A session dropped without `shutdown` still stops: libtorrent is
    /// told to stop at once, and its thread is joined on the blocking pool.
    fn drop(&mut self) {
        if let Some(core) = self.core.take() {
            match Handle::try_current() {
                Ok(runtime) => drop(runtime.spawn_blocking(move || drop(core))),
                Err(_) => drop(core),
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // No change behind these locks is left half done by a panic.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn alert(record: ffi::AlertRecord) -> Option<Alert> {
    let id = TorrentId(record.torrent);
    let piece = u32::try_from(record.piece).ok();
    let count = |value: i64| u64::try_from(value).unwrap_or(0);
    let rate = |value: i32| u64::try_from(value).unwrap_or(0);
    let peers = |value: i32| u32::try_from(value).unwrap_or(0);
    match record.kind {
        ffi::AlertKind::Metadata => Some(Alert::Metadata(id)),
        ffi::AlertKind::PieceFinished => piece.map(|piece| Alert::PieceFinished(id, piece)),
        ffi::AlertKind::HashFailed => piece.map(|piece| Alert::HashFailed(id, piece)),
        ffi::AlertKind::TorrentError => Some(Alert::Error(id, record.message)),
        ffi::AlertKind::Dropped => Some(Alert::Dropped),
        ffi::AlertKind::Stats => Some(Alert::Stats(
            id,
            Stats {
                downloaded: count(record.stats.downloaded),
                uploaded: count(record.stats.uploaded),
                download_rate: rate(record.stats.download_rate),
                upload_rate: rate(record.stats.upload_rate),
                peers: peers(record.stats.peers),
                seeds: peers(record.stats.seeds),
            },
        )),
        _ => None,
    }
}

fn storage_key(info_hashes: InfoHashes) -> StorageKey {
    let mut key = [0; 20];
    if let Some(v2) = info_hashes.v2() {
        key.copy_from_slice(&v2[..20]);
    } else if let Some(v1) = info_hashes.v1() {
        key = v1;
    }
    key
}

fn targets(metainfo: &Metainfo, parts: &[Option<PartHandle>]) -> Vec<Target> {
    metainfo
        .files()
        .iter()
        .enumerate()
        .map(|(index, _)| match parts.get(index).copied().flatten() {
            Some(part) => Target::Part { part, offset: 0 },
            None => Target::Absent,
        })
        .collect()
}

/// libtorrent's priority of each file that is not padding, in order. A
/// file without a part is never fetched.
fn priorities(metainfo: &Metainfo, list: &[FilePriority]) -> Vec<u8> {
    metainfo
        .files()
        .iter()
        .enumerate()
        .filter(|(_, file)| !file.attributes.is_padding)
        .map(
            |(index, _)| match list.get(index).copied().unwrap_or(FilePriority::Normal) {
                FilePriority::Skip => 0,
                FilePriority::Low => 1,
                FilePriority::Normal => 4,
                FilePriority::High => 7,
            },
        )
        .collect()
}

fn bitfield(have: &PieceSet, pieces: u64) -> Vec<u8> {
    let len = usize::try_from(pieces.div_ceil(8)).unwrap_or(0);
    let mut bytes = vec![0; len];
    for piece in 0..pieces {
        let Ok(index) = u32::try_from(piece) else { break };
        if have.contains(index) {
            bytes[usize::try_from(piece / 8).unwrap_or(0)] |= 0x80 >> (piece % 8);
        }
    }
    bytes
}

fn endpoints(peers: &[SocketAddr]) -> Vec<ffi::Endpoint> {
    peers
        .iter()
        .map(|peer| {
            let mut address = [0; 16];
            let is_v4 = match peer {
                SocketAddr::V4(v4) => {
                    address[..4].copy_from_slice(&v4.ip().octets());
                    true
                }
                SocketAddr::V6(v6) => {
                    address.copy_from_slice(&v6.ip().octets());
                    false
                }
            };
            ffi::Endpoint {
                address,
                is_v4,
                port: peer.port(),
            }
        })
        .collect()
}
