//! A torrent added by its info hashes, once its metadata arrived: it is
//! paused, so it fetches nothing more, and reported once. libtorrent's
//! alert for it can be lost when its queue is full, so the storage
//! libtorrent opens for the torrent then tells it too.

use std::collections::HashSet;
use std::sync::Arc;

use super::{Alert, Session, TorrentId, lock};

/// The torrents whose metadata was reported, and those still to pause.
#[derive(Default)]
pub(super) struct Reported {
    done: HashSet<TorrentId>,
    /// Their pause failed, so it is tried again at the next call.
    pausing: Vec<TorrentId>,
}

impl Reported {
    pub(super) fn forget(&mut self, id: TorrentId) {
        self.done.remove(&id);
        self.pausing.retain(|pausing| *pausing != id);
    }
}

impl Session {
    /// Moves every `Metadata` in `alerts` to the end, with one for each
    /// torrent whose storage opened instead, each torrent still added once,
    /// and pauses those torrents.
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
        arrived.append(&mut reported.pausing);
        let added: Vec<TorrentId> = {
            let disks = self.lock_disks();
            arrived.into_iter().filter(|id| disks.contains_key(id)).collect()
        };
        for id in added {
            if reported.done.contains(&id) || reported.pausing.contains(&id) {
                continue;
            }
            if !self.core().session.pause_torrent(id.0) {
                reported.pausing.push(id);
                continue;
            }
            reported.done.insert(id);
            alerts.push(Alert::Metadata(id));
        }
    }

    /// The torrents whose storage opened since the last call. One whose
    /// add has not returned yet is kept for the next.
    fn opened(&self) -> Vec<TorrentId> {
        let signals = self.host.take_fetched();
        let disks = self.lock_disks();
        let mut opened = Vec::new();
        for fetched in signals {
            let found = disks
                .iter()
                .find(|(_, (_, disk))| Arc::ptr_eq(disk, &fetched.disk));
            match found {
                Some((id, _)) => opened.push(*id),
                None if self.host.is_expected(&fetched) => self.host.keep_fetched(fetched),
                None => {}
            }
        }
        opened
    }
}
