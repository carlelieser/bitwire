//! What a torrent attempt has done: the pieces verified on disk, those
//! verified since the last flush, and the totals sent and received, which
//! never go down (ARCHITECTURE §6.3, "Progress").

use std::sync::Arc;

use bw_core::ports::SwarmStats;
use bw_core::torrent::{FilePriority, Metainfo, TorrentProgress};

pub(crate) struct Tally {
    pub torrent: Arc<Metainfo>,
    /// As stored: the pieces flushed, and the totals.
    pub progress: TorrentProgress,
    /// One per file, as stored with the torrent.
    pub priorities: Vec<FilePriority>,
    /// Pieces the session verified whose bytes are not flushed yet; a
    /// piece is recorded only once they are.
    pub pending: Vec<u32>,
    /// The totals when the session joined, which its stats add to.
    base: (u64, u64),
    pub stats: SwarmStats,
    /// How many pieces were on disk when the attempt began: a failure
    /// after more were flushed starts its retries over, and one after
    /// none counts against them, so a swarm that never lets the job
    /// finish runs out of retries.
    held_at_start: u32,
}

impl Tally {
    pub fn new(torrent: Arc<Metainfo>, progress: TorrentProgress, priorities: Vec<FilePriority>) -> Self {
        let base = (progress.downloaded, progress.uploaded);
        let have_count = progress.have.count();
        Self {
            torrent,
            progress,
            priorities,
            pending: Vec::new(),
            base,
            stats: SwarmStats::default(),
            held_at_start: have_count,
        }
    }

    /// The session joined again: its counts start from zero.
    pub fn rejoined(&mut self) {
        self.base = (self.progress.downloaded, self.progress.uploaded);
        self.stats = SwarmStats::default();
    }

    pub fn verified(&mut self, piece: u32) {
        let is_known = self.progress.have.contains(piece) || self.pending.contains(&piece);
        let is_in_torrent = u64::from(piece) < self.torrent.piece_count();
        if is_known || !is_in_torrent {
            return;
        }
        self.pending.push(piece);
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
        for piece in self.pending.drain(..) {
            self.progress.have.insert(piece);
        }
    }

    fn is_held(&self, piece: u32) -> bool {
        self.progress.have.contains(piece) || self.pending.contains(&piece)
    }

    /// Whether every piece holding a byte of a selected file is verified.
    pub fn is_done(&self) -> bool {
        let pieces = self.selected_pieces();
        pieces.into_iter().all(|piece| self.is_held(piece))
    }

    /// The bytes of selected files in recorded pieces.
    pub fn completed_bytes(&self) -> u64 {
        let selected = |file: usize| self.is_selected(file);
        let in_piece = |piece: u32| -> u64 {
            let spans = self.torrent.spans_of_piece(u64::from(piece));
            spans
                .iter()
                .filter(|span| selected(span.file))
                .map(|span| span.range.end - span.range.start)
                .sum()
        };
        self.progress.have.iter().map(in_piece).sum()
    }

    /// The bytes of the selected files.
    pub fn selected_bytes(&self) -> u64 {
        let files = self.torrent.files().iter().enumerate();
        files
            .filter(|(index, _)| self.is_selected(*index))
            .map(|(_, file)| file.size)
            .sum()
    }

    pub fn is_selected(&self, file: usize) -> bool {
        let priority = self.priorities.get(file);
        let is_written = self
            .torrent
            .files()
            .get(file)
            .is_some_and(|file| file.is_written());
        is_written && priority.is_some_and(|priority| priority.is_selected())
    }

    fn selected_pieces(&self) -> Vec<u32> {
        let files = 0..self.torrent.files().len();
        let ranges = files
            .filter(|file| self.is_selected(*file))
            .map(|file| self.torrent.pieces_of_file(file));
        let pieces = ranges.flatten().filter_map(|piece| u32::try_from(piece).ok());
        pieces.collect()
    }
}
