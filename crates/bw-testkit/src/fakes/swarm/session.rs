//! One fake session: each event is one step, taken when it is asked for.
//! Metadata first when the job has none, then one piece per event, best
//! priority and lowest index first, each followed by its stats; then
//! `Finished`, then uploads while the script has any.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, Retry, StoragePort, SwarmEvent, SwarmJob, SwarmSession, SwarmStats};
use bw_core::torrent::{FilePriority, Metainfo};
use bytes::Bytes;

use super::{Records, Seeded};

type Rates = (Option<u64>, Option<u64>);

pub(crate) struct FakeSession {
    job: SwarmJob,
    seeded: Arc<Seeded>,
    storage: Arc<dyn StoragePort>,
    records: Records,
    told: Mutex<(Vec<FilePriority>, Rates)>,
    corrupted: HashSet<u32>,
    stats: SwarmStats,
    verified: u32,
    has_stats_due: bool,
    has_metadata: bool,
    has_finished: bool,
    has_failed: bool,
}

impl FakeSession {
    pub fn new(job: SwarmJob, seeded: Arc<Seeded>, storage: Arc<dyn StoragePort>, records: Records) -> Self {
        let rates = (job.down, job.up);
        {
            let mut records = records.lock().expect("swarm lock");
            let told = records.entry(job.job).or_default();
            told.joins += 1;
            told.is_live = true;
            told.rates.push(rates);
            told.priorities.push(job.priorities.clone());
        }
        let stats = SwarmStats {
            peers: seeded.script.peers,
            seeds: seeded.script.seeds,
            ..SwarmStats::default()
        };
        Self {
            told: Mutex::new((job.priorities.clone(), rates)),
            job,
            seeded,
            storage,
            records,
            corrupted: HashSet::new(),
            stats,
            verified: 0,
            has_stats_due: false,
            has_metadata: false,
            has_finished: false,
            has_failed: false,
        }
    }

    async fn step(&mut self) -> Option<SwarmEvent> {
        if std::mem::take(&mut self.has_stats_due) {
            return Some(SwarmEvent::Stats(self.stats));
        }
        let Some(torrent) = self.job.torrent.clone() else {
            return self.metadata();
        };
        if self.has_failed {
            return None;
        }
        if self
            .seeded
            .script
            .fail_after
            .is_some_and(|after| self.verified >= after)
        {
            self.has_failed = true;
            let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "every peer left");
            return Some(SwarmEvent::Failed(failure.into()));
        }
        if let Some(piece) = self.wanted(&torrent) {
            return Some(self.fetch(&torrent, piece).await);
        }
        if !std::mem::replace(&mut self.has_finished, true) {
            return Some(SwarmEvent::Finished);
        }
        self.upload()
    }

    fn metadata(&mut self) -> Option<SwarmEvent> {
        let is_due = !self.has_metadata && !self.seeded.script.withholds_metadata;
        self.has_metadata = true;
        is_due.then(|| SwarmEvent::Metadata(Arc::clone(&self.seeded.torrent)))
    }

    /// The missing piece of the best priority, lowest first, that holds a
    /// byte of a file this session has a part for.
    fn wanted(&self, torrent: &Metainfo) -> Option<u32> {
        let priorities = self.told.lock().expect("session lock").0.clone();
        let worth = |piece: u64| {
            let spans = torrent.spans_of_piece(piece);
            let wanted = spans.iter().filter(|span| self.has_part(span.file));
            wanted
                .map(|span| rank(priorities.get(span.file)))
                .max()
                .unwrap_or(0)
        };
        let missing = (0..torrent.piece_count()).filter(|&piece| !self.job.have.contains(piece as u32));
        let best = missing
            .map(|piece| (worth(piece), std::cmp::Reverse(piece)))
            .filter(|(worth, _)| *worth > 0)
            .max()?;
        u32::try_from(best.1.0).ok()
    }

    fn has_part(&self, file: usize) -> bool {
        self.job.parts.get(file).is_some_and(Option::is_some)
    }

    async fn fetch(&mut self, torrent: &Metainfo, piece: u32) -> SwarmEvent {
        let is_corrupt = self.seeded.script.corrupt.contains(&piece) && self.corrupted.insert(piece);
        for span in torrent.spans_of_piece(u64::from(piece)) {
            let Some(Some(part)) = self.job.parts.get(span.file) else {
                continue;
            };
            let range = usize::try_from(span.range.start).expect("in memory")
                ..usize::try_from(span.range.end).expect("in memory");
            let mut data = self.seeded.files[span.file][range].to_vec();
            if is_corrupt {
                data[0] ^= 0xff;
            }
            if let Err(error) = self
                .storage
                .write_at(part, span.range.start, Bytes::from(data))
                .await
            {
                self.has_failed = true;
                return SwarmEvent::StorageFailed(error);
            }
        }
        let size = torrent.piece_size(u64::from(piece));
        self.stats.downloaded += size;
        self.stats.download_rate = size;
        self.has_stats_due = true;
        if is_corrupt {
            return SwarmEvent::PieceFailed(piece);
        }
        self.job.have.insert(piece);
        self.verified += 1;
        SwarmEvent::PieceVerified(piece)
    }

    fn upload(&mut self) -> Option<SwarmEvent> {
        let up = self.told.lock().expect("session lock").1.1;
        let amount = self.seeded.script.upload_per_event.min(up.unwrap_or(u64::MAX));
        if amount == 0 {
            return None;
        }
        self.stats.uploaded += amount;
        self.stats.upload_rate = amount;
        self.stats.download_rate = 0;
        Some(SwarmEvent::Stats(self.stats))
    }

    fn record(&self, change: impl FnOnce(&mut super::Told)) {
        let mut records = self.records.lock().expect("swarm lock");
        change(records.entry(self.job.job).or_default());
    }
}

fn rank(priority: Option<&FilePriority>) -> u8 {
    match priority {
        Some(FilePriority::High) => 3,
        Some(FilePriority::Normal) => 2,
        Some(FilePriority::Low) => 1,
        Some(FilePriority::Skip) | None => 0,
    }
}

#[async_trait]
impl SwarmSession for FakeSession {
    async fn next_event(&mut self) -> SwarmEvent {
        match self.step().await {
            Some(event) => event,
            None => std::future::pending().await,
        }
    }

    fn set_rates(&self, down: Option<u64>, up: Option<u64>) {
        self.told.lock().expect("session lock").1 = (down, up);
        self.record(|told| told.rates.push((down, up)));
    }

    fn set_file_priorities(&self, priorities: &[FilePriority]) {
        self.told.lock().expect("session lock").0 = priorities.to_vec();
        self.record(|told| told.priorities.push(priorities.to_vec()));
    }

    async fn leave(self: Box<Self>) {
        for part in self.job.parts.iter().flatten() {
            // A part that cannot flush failed a write, which was reported.
            self.storage.flush(part).await.ok();
        }
    }
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        self.record(|told| told.is_live = false);
    }
}
