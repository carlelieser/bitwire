//! What a torrent attempt has done: the pieces verified on disk, those
//! verified since the last flush, and the totals sent and received, which
//! never go down (ARCHITECTURE §6.3, "Progress"). What the selection asks
//! for is worked out once per attempt, so each piece the session verifies
//! costs the same whatever the torrent's size.

use std::sync::Arc;

use bw_core::ports::SwarmStats;
use bw_core::torrent::{Metainfo, PieceSet, TorrentProgress};

#[cfg(test)]
mod tests;

pub(crate) struct Tally {
    pub torrent: Arc<Metainfo>,
    /// As stored: priorities, the pieces flushed, and the totals.
    pub progress: TorrentProgress,
    /// Pieces the session verified whose bytes are not flushed yet; a
    /// piece is recorded only once they are.
    pending: Pending,
    wanted: Wanted,
    /// The bytes of selected files in recorded pieces.
    completed: u64,
    /// Wanted pieces neither recorded nor pending.
    missing: u64,
    /// The totals when the session joined, which its stats add to.
    base: (u64, u64),
    pub stats: SwarmStats,
    /// How many pieces were on disk when the attempt began: a failure
    /// after more were flushed starts its retries over, and one after
    /// none counts against them, so a swarm that never lets the job
    /// finish runs out of retries.
    held_at_start: u32,
    /// Every step any loop of the tally took, for the test that counts them.
    #[cfg(test)]
    steps: std::sync::atomic::AtomicU64,
}

/// Pieces verified and not flushed: a set to ask, a list to drain.
#[derive(Default)]
struct Pending {
    set: PieceSet,
    list: Vec<u32>,
}

/// What the selection asks of each piece.
struct Wanted {
    /// The pieces that hold a byte of a selected file.
    pieces: PieceSet,
    /// The bytes of selected files in each piece.
    bytes: Vec<u32>,
    /// The bytes of the selected files.
    total: u64,
}

impl Tally {
    pub fn new(torrent: Arc<Metainfo>, progress: TorrentProgress) -> Self {
        let wanted = Wanted::of(&torrent, &progress);
        let pieces = wanted.pieces.len();
        let held = progress
            .have
            .iter()
            .filter(|&piece| wanted.pieces.contains(piece));
        let held = held.count() as u64;
        let completed = progress.have.iter().map(|piece| wanted.bytes_of(piece)).sum();
        Self {
            base: (progress.downloaded, progress.uploaded),
            held_at_start: progress.have.count(),
            missing: u64::from(wanted.pieces.count()) - held,
            pending: Pending {
                set: PieceSet::empty(pieces),
                list: Vec::new(),
            },
            completed,
            wanted,
            torrent,
            progress,
            stats: SwarmStats::default(),
            #[cfg(test)]
            steps: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Counts one step of a loop, in tests.
    fn step(&self) {
        #[cfg(test)]
        self.steps.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// The session joined again: its counts start from zero.
    pub fn rejoined(&mut self) {
        self.base = (self.progress.downloaded, self.progress.uploaded);
        self.stats = SwarmStats::default();
    }

    pub fn verified(&mut self, piece: u32) {
        let is_known = self.progress.have.contains(piece) || self.pending.set.contains(piece);
        if is_known || !self.pending.set.insert(piece) {
            return;
        }
        self.pending.list.push(piece);
        if self.wanted.pieces.contains(piece) {
            self.missing -= 1;
        }
    }

    /// Whether pieces wait for a flush to be recorded.
    pub fn has_pending(&self) -> bool {
        !self.pending.list.is_empty()
    }

    /// Whether more pieces are on disk than when the attempt began.
    pub fn has_progressed(&self) -> bool {
        self.progress.have.count() > self.held_at_start
    }

    /// A session's stats are its counts since it joined.
    pub fn counted(&mut self, stats: SwarmStats) {
        self.stats = stats;
        self.progress.downloaded = self.progress.downloaded.max(self.base.0 + stats.downloaded);
        self.progress.uploaded = self.progress.uploaded.max(self.base.1 + stats.uploaded);
    }

    /// Records the pending pieces, their bytes flushed.
    pub fn record_flushed(&mut self) {
        for piece in std::mem::take(&mut self.pending.list) {
            self.step();
            self.pending.set.remove(piece);
            self.progress.have.insert(piece);
            self.completed += self.wanted.bytes_of(piece);
        }
    }

    /// Whether every piece holding a byte of a selected file is verified.
    pub fn is_done(&self) -> bool {
        self.missing == 0
    }

    /// The bytes of selected files in recorded pieces.
    pub fn completed_bytes(&self) -> u64 {
        self.completed
    }

    /// The bytes of the selected files.
    pub fn selected_bytes(&self) -> u64 {
        self.wanted.total
    }

    /// The indexes of the selected files that are written.
    pub fn selected_files(&self) -> impl Iterator<Item = usize> + '_ {
        let files = self.torrent.files().iter().enumerate();
        files
            .filter(|(index, file)| {
                file.is_written()
                    && self
                        .progress
                        .priorities
                        .get(*index)
                        .is_some_and(|priority| priority.is_selected())
            })
            .map(|(index, _)| index)
    }
}

impl Wanted {
    /// Each selected file's bytes, piece by piece: once per file and per
    /// piece it spans.
    fn of(torrent: &Metainfo, progress: &TorrentProgress) -> Self {
        let pieces = u32::try_from(torrent.piece_count()).unwrap_or(u32::MAX);
        let mut wanted = Self {
            pieces: PieceSet::empty(pieces),
            bytes: vec![0; pieces as usize],
            total: 0,
        };
        let length = torrent.piece_length();
        for (index, file) in torrent.files().iter().enumerate() {
            let is_selected = progress
                .priorities
                .get(index)
                .is_some_and(|priority| priority.is_selected());
            if !(is_selected && file.is_written()) {
                continue;
            }
            wanted.total += file.size;
            let end = file.offset + file.size;
            for piece in torrent.pieces_of_file(index) {
                let span = end.min((piece + 1) * length) - file.offset.max(piece * length);
                wanted.add(piece, span);
            }
        }
        wanted
    }

    fn add(&mut self, piece: u64, span: u64) {
        let Ok(index) = u32::try_from(piece) else {
            return;
        };
        self.pieces.insert(index);
        if let Some(bytes) = self.bytes.get_mut(index as usize) {
            *bytes += u32::try_from(span).unwrap_or(u32::MAX);
        }
    }

    fn bytes_of(&self, piece: u32) -> u64 {
        self.bytes.get(piece as usize).copied().map_or(0, u64::from)
    }
}
