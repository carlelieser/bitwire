//! What the engine keeps of a torrent job beside its row (ARCHITECTURE
//! §8.1, `torrents` and `torrent_progress`): the torrent and its file
//! priorities, written when the job is added, its metadata arrives, or its
//! selection changes, and what changes as it runs, written at checkpoints.

use std::sync::Arc;
use std::time::Duration;

use super::error::MetainfoError;
use super::magnet::{Magnet, MagnetErrorKind};
use super::metainfo::Metainfo;
use super::piece_set::PieceSet;
use super::seeding::{Ratio, SeedLimits};
use super::selection::FilePriority;

/// The bytes a torrent was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredMetainfo {
    /// A `.torrent` file, with its trackers and v2 piece layers.
    Torrent(Arc<Vec<u8>>),
    /// The info dictionary peers sent for a magnet link (BEP 9).
    Info(Arc<Vec<u8>>),
}

impl StoredMetainfo {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Torrent(bytes) | Self::Info(bytes) => bytes,
        }
    }

    /// Reads the bytes again, as they were checked when stored.
    pub fn parse(&self) -> Result<Metainfo, MetainfoError> {
        match self {
            Self::Torrent(bytes) => Metainfo::parse(bytes),
            Self::Info(bytes) => Metainfo::from_stored_info(bytes),
        }
    }
}

/// A torrent job's torrent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TorrentRecord {
    /// `None` until a magnet job's metadata arrives.
    pub metainfo: Option<StoredMetainfo>,
    /// The magnet link the job was added with, trackers, peers, and `so`
    /// included; the job's input keeps its hashes alone (FEATURES F-2.10,
    /// "One input per torrent").
    pub magnet: Option<String>,
    /// Where each file of the torrent was placed below the job's folder,
    /// in the torrent's order, its components joined by `/`; empty for a
    /// file that is never written, and none until the files are laid out.
    /// Kept, so a later change to how names are cleaned never moves the
    /// files of a torrent already on disk.
    pub placed: Vec<String>,
    /// One per file of the torrent, in its order; empty before metadata.
    /// Rewritten alone by `StateWrite::PutTorrentPriorities` when the
    /// selection changes, never by a checkpoint; `StateWrite::PutTorrent`
    /// sets them only where no torrent is stored.
    pub priorities: Vec<FilePriority>,
}

impl TorrentRecord {
    /// The magnet link the job was added with, read again.
    pub fn magnet(&self) -> Option<Result<Magnet, MagnetErrorKind>> {
        self.magnet.as_deref().map(Magnet::parse)
    }
}

/// What a torrent job has done, stored at each checkpoint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TorrentProgress {
    /// The pieces verified on disk: a piece is put here only once
    /// `StoragePort::flush` of its bytes has returned.
    pub have: PieceSet,
    /// Payload bytes sent and received over the job's life; they never
    /// go down.
    pub uploaded: u64,
    pub downloaded: u64,
    /// Time spent seeding, not counting time held on a metered network.
    pub seeded_for: Duration,
}

/// A job's own seeding limit: the setting's, none, or its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeedLimit<T> {
    #[default]
    Default,
    Unlimited,
    At(T),
}

impl<T> SeedLimit<T> {
    /// The limit in effect when the setting is `default`.
    pub fn or(self, default: Option<T>) -> Option<T> {
        match self {
            Self::Default => default,
            Self::Unlimited => None,
            Self::At(limit) => Some(limit),
        }
    }
}

/// A torrent job's own options, kept with its row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwarmOptions {
    pub seed_ratio: SeedLimit<Ratio>,
    pub seed_time: SeedLimit<Duration>,
    /// Bytes per second it uploads at most, under the engine's limit;
    /// `None` has none of its own.
    pub upload_limit: Option<u64>,
    /// Pieces are fetched in order, for preview (FEATURES F-2.10).
    pub is_sequential: bool,
}

impl SwarmOptions {
    /// The limits in effect when the settings give `defaults`.
    pub fn limits(&self, defaults: SeedLimits) -> SeedLimits {
        SeedLimits {
            ratio: self.seed_ratio.or(defaults.ratio),
            time: self.seed_time.or(defaults.time),
        }
    }
}
