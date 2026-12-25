use std::sync::Arc;
use std::time::Duration;

use super::error::MetainfoError;
use super::magnet::{Magnet, MagnetErrorKind};
use super::metainfo::Metainfo;
use super::piece_set::PieceSet;
use super::seeding::{Ratio, SeedLimits};
use super::selection::FilePriority;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredMetainfo {
    Torrent(Arc<Vec<u8>>),
    Info(Arc<Vec<u8>>),
}

impl StoredMetainfo {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Torrent(bytes) | Self::Info(bytes) => bytes,
        }
    }

    pub fn parse(&self) -> Result<Metainfo, MetainfoError> {
        match self {
            Self::Torrent(bytes) => Metainfo::parse(bytes),
            Self::Info(bytes) => Metainfo::from_stored_info(bytes),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TorrentRecord {
    pub metainfo: Option<StoredMetainfo>,
    pub magnet: Option<String>,
    /// Kept, so a later change to how names are cleaned never moves files already on disk.
    pub placed: Vec<String>,
    /// Rewritten only by `StateWrite::PutTorrentPriorities`, never by a checkpoint.
    pub priorities: Vec<FilePriority>,
}

impl TorrentRecord {
    pub fn magnet(&self) -> Option<Result<Magnet, MagnetErrorKind>> {
        self.magnet.as_deref().map(Magnet::parse)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TorrentProgress {
    /// Only once `StoragePort::flush` of the piece's bytes has returned.
    pub have: PieceSet,
    pub uploaded: u64,
    pub downloaded: u64,
    pub seeded_for: Duration,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeedLimit<T> {
    #[default]
    Default,
    Unlimited,
    At(T),
}

impl<T> SeedLimit<T> {
    pub fn or(self, default: Option<T>) -> Option<T> {
        match self {
            Self::Default => default,
            Self::Unlimited => None,
            Self::At(limit) => Some(limit),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwarmOptions {
    pub seed_ratio: SeedLimit<Ratio>,
    pub seed_time: SeedLimit<Duration>,
    pub upload_limit: Option<u64>,
    pub is_sequential: bool,
}

impl SwarmOptions {
    pub fn limits(&self, defaults: SeedLimits) -> SeedLimits {
        SeedLimits {
            ratio: self.seed_ratio.or(defaults.ratio),
            time: self.seed_time.or(defaults.time),
        }
    }
}
