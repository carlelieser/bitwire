//! The hashes that name a torrent: SHA-1 of its info dictionary for v1,
//! SHA-256 for v2 (BEP 52); a hybrid torrent has both.

use std::fmt;

use data_encoding::BASE32;
use sha1::Sha1;
use sha2::{Digest as _, Sha256};

use crate::checksum::Digest;

/// Which BitTorrent versions a torrent speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TorrentVersion {
    V1,
    V2,
    Hybrid,
}

impl TorrentVersion {
    /// The wire name.
    pub fn name(self) -> &'static str {
        match self {
            Self::V1 => "v1",
            Self::V2 => "v2",
            Self::Hybrid => "hybrid",
        }
    }
}

/// A torrent's info hashes; at least one is present.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct InfoHashes {
    v1: Option<[u8; 20]>,
    v2: Option<[u8; 32]>,
}

impl InfoHashes {
    /// `None` when both are absent.
    pub fn new(v1: Option<[u8; 20]>, v2: Option<[u8; 32]>) -> Option<Self> {
        (v1.is_some() || v2.is_some()).then_some(Self { v1, v2 })
    }

    /// The hashes of the info dictionary `info`, as sent: v1 when the
    /// torrent has a v1 file list, v2 when it has a file tree.
    pub fn of_info(info: &[u8], version: TorrentVersion) -> Self {
        let has_v1 = version != TorrentVersion::V2;
        let has_v2 = version != TorrentVersion::V1;
        Self {
            v1: has_v1.then(|| Sha1::digest(info).into()),
            v2: has_v2.then(|| Sha256::digest(info).into()),
        }
    }

    pub fn v1(&self) -> Option<[u8; 20]> {
        self.v1
    }

    pub fn v2(&self) -> Option<[u8; 32]> {
        self.v2
    }

    /// What trackers know the torrent by: the v1 hash, then the v2 hash cut
    /// to its first 20 bytes (BEP 52). A hybrid torrent is in both swarms,
    /// so it announces both.
    pub fn announce_hashes(&self) -> Vec<[u8; 20]> {
        let truncated = self.v2.map(|v2| {
            let mut cut = [0; 20];
            cut.copy_from_slice(&v2[..20]);
            cut
        });
        self.v1.into_iter().chain(truncated).collect()
    }

    pub fn version(&self) -> TorrentVersion {
        match (self.v1, self.v2) {
            (Some(_), Some(_)) => TorrentVersion::Hybrid,
            (None, Some(_)) => TorrentVersion::V2,
            _ => TorrentVersion::V1,
        }
    }

    /// Whether `self`, the hashes of a torrent's metadata, are of the
    /// torrent `named` names (a magnet link, a job): it carries every hash
    /// `named` has, each equal. A v1-only torrent is not the one a hybrid
    /// link names, though their v1 hashes agree.
    pub fn is_same_torrent(&self, named: &Self) -> bool {
        let has_v1 = carries(self.v1, named.v1);
        let has_v2 = carries(self.v2, named.v2);
        has_v1 && has_v2
    }

    /// The v2 hash when there is one, else the v1 hash, as lowercase hex:
    /// the one name of the torrent, the same for every client.
    pub fn primary_hex(&self) -> String {
        match (self.v2, self.v1) {
            (Some(v2), _) => Digest::from_bytes(v2.to_vec()).to_hex(),
            (None, Some(v1)) => Digest::from_bytes(v1.to_vec()).to_hex(),
            (None, None) => String::new(),
        }
    }

    /// The magnet link that names the torrent by its hashes alone, v1
    /// first: a torrent job's input, whatever it was added from (FEATURES
    /// F-2.10, "One input per torrent").
    pub fn magnet(&self) -> String {
        let v1 = self.v1_hex().map(|hex| format!("xt=urn:btih:{hex}"));
        let v2 = self.v2_hex().map(|hex| format!("xt=urn:btmh:1220{hex}"));
        let topics: Vec<String> = v1.into_iter().chain(v2).collect();
        format!("magnet:?{}", topics.join("&"))
    }

    /// Whether `other` names the same info dictionary: both hash one
    /// dictionary, so one equal hash makes the other equal too, and a
    /// v1 link names the hybrid torrent its hash is of.
    pub fn shares_a_hash(&self, other: &Self) -> bool {
        let is_v1_shared = self.v1.is_some() && self.v1 == other.v1;
        let is_v2_shared = self.v2.is_some() && self.v2 == other.v2;
        is_v1_shared || is_v2_shared
    }

    pub fn v1_hex(&self) -> Option<String> {
        self.v1.map(|hash| Digest::from_bytes(hash.to_vec()).to_hex())
    }

    pub fn v2_hex(&self) -> Option<String> {
        self.v2.map(|hash| Digest::from_bytes(hash.to_vec()).to_hex())
    }
}

/// Whether `held` has the hash `named` asks for, when it asks for one.
fn carries<T: PartialEq>(held: Option<T>, named: Option<T>) -> bool {
    named.is_none_or(|named| held == Some(named))
}

impl fmt::Debug for InfoHashes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InfoHashes")
            .field("v1", &self.v1_hex())
            .field("v2", &self.v2_hex())
            .finish()
    }
}

/// A v1 hash written as 40 hex digits or 32 base32 letters (`urn:btih:`).
pub fn parse_v1(text: &str) -> Option<[u8; 20]> {
    let bytes = match text.len() {
        40 => Digest::from_hex(text)?.as_bytes().to_vec(),
        32 => BASE32.decode(text.to_ascii_uppercase().as_bytes()).ok()?,
        _ => return None,
    };
    bytes.try_into().ok()
}

/// A v2 hash written as a SHA-256 multihash in hex (`urn:btmh:1220…`).
pub fn parse_v2(text: &str) -> Option<[u8; 32]> {
    let hex = text.strip_prefix("1220")?;
    if hex.len() != 64 {
        return None;
    }
    Digest::from_hex(hex)?.as_bytes().try_into().ok()
}
