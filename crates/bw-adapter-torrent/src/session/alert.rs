//! What a session reports, copied out of libtorrent's alerts.

use super::TorrentId;
use crate::ffi;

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
    /// A peer was refused: at a local address the torrent may not reach, or
    /// on a privileged port (F-2.10 "Peer addresses").
    PeerBlocked(TorrentId),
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

pub(super) fn alert(record: ffi::AlertRecord) -> Option<Alert> {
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
        ffi::AlertKind::PeerBlocked => Some(Alert::PeerBlocked(id)),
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
