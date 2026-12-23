//! The core's view of a torrent, in the forms libtorrent takes.

use std::net::SocketAddr;

use bw_core::path::PartHandle;
use bw_core::torrent::{FilePriority, InfoHashes, Metainfo, PieceSet};

use crate::disk::Target;
use crate::ffi;
use crate::host::StorageKey;

pub(super) fn storage_key(info_hashes: InfoHashes) -> StorageKey {
    let mut key = [0; 20];
    if let Some(v2) = info_hashes.v2() {
        key.copy_from_slice(&v2[..20]);
    } else if let Some(v1) = info_hashes.v1() {
        key = v1;
    }
    key
}

pub(super) fn targets(metainfo: &Metainfo, parts: &[Option<PartHandle>]) -> Vec<Target> {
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
pub(super) fn priorities(metainfo: &Metainfo, list: &[FilePriority]) -> Vec<u8> {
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

/// The core's reading of `metainfo`, for libtorrent to match.
pub(super) fn shape(metainfo: &Metainfo) -> ffi::TorrentShape {
    let files = metainfo
        .files()
        .iter()
        .filter(|file| !file.attributes.is_padding)
        .map(|file| ffi::FileShape {
            size: file.size,
            offset: file.offset,
        })
        .collect();
    ffi::TorrentShape {
        piece_length: metainfo.piece_length(),
        piece_count: metainfo.piece_count(),
        files,
    }
}

pub(super) fn bitfield(have: &PieceSet, pieces: u64) -> Vec<u8> {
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

pub(super) fn endpoints(peers: &[SocketAddr]) -> Vec<ffi::Endpoint> {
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
