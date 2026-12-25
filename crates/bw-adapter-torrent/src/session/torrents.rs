use std::net::SocketAddr;
use std::sync::Arc;

use bw_core::path::PartHandle;
use bw_core::ports::{StorageError, StoragePort};
use bw_core::torrent::{FilePriority, InfoHashes, Metainfo, PieceSet};

use super::adding::Adding;
use super::request::{bitfield, endpoints, priorities, shape, storage_key, targets};
use super::{Session, SessionError, TorrentId};
use crate::disk::Layout;
use crate::ffi;
use crate::host::{StorageKey, TorrentDisk};

/// libtorrent gets the info dictionary and v2 piece layers alone, so no
/// tracker or web seed reaches it.
pub struct AddTorrent<'a> {
    pub metainfo: &'a Metainfo,
    pub is_discovery_allowed: bool,
    pub parts: &'a [Option<PartHandle>],
    pub priorities: &'a [FilePriority],
    pub have: &'a PieceSet,
    pub peers: &'a [SocketAddr],
    pub storage: Arc<dyn StoragePort>,
}

pub struct AddMagnet<'a> {
    pub info_hashes: InfoHashes,
    pub peers: &'a [SocketAddr],
    pub storage: Arc<dyn StoragePort>,
    pub is_discovery_allowed: bool,
}

impl Session {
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
            shape: shape(metainfo),
            peers: endpoints(torrent.peers),
            is_private: metainfo.is_private(),
            is_discovery_allowed: torrent.is_discovery_allowed,
        };
        let disk = TorrentDisk::new(Some(layout), torrent.storage, Arc::clone(&self.wake))
            .with_held_reads(self.max_held_reads);
        self.add_request(storage_key(metainfo.info_hashes()), disk, request)
            .await
    }

    pub async fn add_magnet(&self, magnet: AddMagnet<'_>) -> Result<TorrentId, SessionError> {
        let AddMagnet {
            info_hashes,
            peers,
            storage,
            is_discovery_allowed,
        } = magnet;
        let request = ffi::AddTorrent {
            torrent: Vec::new(),
            v1: info_hashes.v1().map(|v1| v1.to_vec()).unwrap_or_default(),
            v2: info_hashes.v2().map(|v2| v2.to_vec()).unwrap_or_default(),
            have: Vec::new(),
            priorities: Vec::new(),
            shape: ffi::TorrentShape {
                piece_length: 0,
                piece_count: 0,
                files: Vec::new(),
            },
            peers: endpoints(peers),
            is_private: false,
            is_discovery_allowed,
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
        let adding = Adding {
            key,
            disk: Arc::new(disk),
            core: Arc::clone(self.core()),
            host: Arc::clone(&self.host),
            disks: Arc::clone(&self.disks),
        };
        adding.run(request).await
    }

    pub async fn remove(&self, id: TorrentId) -> Result<(), StorageError> {
        match self.detach(id) {
            Some(disk) => disk.close().await,
            None => Ok(()),
        }
    }

    /// Waits until no queued write can land after the core deletes a part,
    /// and flushes nothing.
    pub async fn remove_for_deletion(&self, id: TorrentId) {
        if let Some(disk) = self.detach(id) {
            disk.drain().await;
        }
    }

    fn detach(&self, id: TorrentId) -> Option<Arc<TorrentDisk>> {
        let removed = self.lock_disks().remove(&id);
        super::lock(&self.reported).forget(id);
        self.stats.forget(id);
        self.core().session.remove_torrent(id.0);
        let (key, disk) = removed?;
        self.host.forget(&key, &disk);
        Some(disk)
    }

    /// `Some(0)` stops that direction, which libtorrent's own limits cannot.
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
        self.core().session.set_limits(id.0, &limits);
    }

    pub fn set_priorities(&self, id: TorrentId, metainfo: &Metainfo, list: &[FilePriority]) {
        self.core()
            .session
            .set_priorities(id.0, &priorities(metainfo, list));
    }

    pub fn held_reads(&self, id: TorrentId) -> usize {
        self.disk(id).map_or(0, |disk| disk.held_reads())
    }

    pub fn set_local_peers(&self, id: TorrentId, is_allowed: bool) {
        self.core().session.set_local_peers(id.0, is_allowed);
    }

    pub fn allow_discovery(&self, id: TorrentId) -> Result<(), SessionError> {
        match self.core().session.allow_discovery(id.0) {
            true => Ok(()),
            false => Err(SessionError("discovery could not be allowed".to_owned())),
        }
    }

    pub fn add_peers(&self, id: TorrentId, peers: &[SocketAddr]) {
        self.core().session.connect_peers(id.0, &endpoints(peers));
    }
}
