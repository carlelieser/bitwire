//! A torrent added by its info hashes, once its metadata arrived: it is
//! paused, so it fetches nothing more, and reported once. libtorrent's
//! alert for it can be lost when its queue is full, so the storage
//! libtorrent opens for the torrent then tells it too.

use std::collections::HashSet;

use super::{Alert, Session, TorrentId, lock};

/// The torrents whose metadata was reported.
pub(super) type Reported = HashSet<TorrentId>;

impl Session {
    /// Moves every `Metadata` in `alerts` to the end, with one for each
    /// torrent whose storage opened instead, each torrent once, and pauses
    /// those torrents.
    pub(super) fn report_metadata(&self, alerts: &mut Vec<Alert>) {
        let mut arrived: Vec<TorrentId> = alerts
            .iter()
            .filter_map(|alert| match alert {
                Alert::Metadata(id) => Some(*id),
                _ => None,
            })
            .collect();
        alerts.retain(|alert| !matches!(alert, Alert::Metadata(_)));
        arrived.extend(self.opened());
        let mut reported = lock(&self.reported);
        for id in arrived {
            if reported.insert(id) {
                self.core().session.pause_torrent(id.0);
                alerts.push(Alert::Metadata(id));
            }
        }
    }

    /// The torrents whose storage opened since the last call. One whose
    /// add has not returned yet is kept for the next.
    fn opened(&self) -> Vec<TorrentId> {
        let keys = self.host.take_fetched();
        let disks = self.lock_disks();
        let mut opened = Vec::new();
        for key in keys {
            let found = disks.iter().find(|(_, (known, _))| *known == key);
            match found {
                Some((id, _)) => opened.push(*id),
                None if self.host.is_expected(&key) => self.host.keep_fetched(key),
                None => {}
            }
        }
        opened
    }
}
