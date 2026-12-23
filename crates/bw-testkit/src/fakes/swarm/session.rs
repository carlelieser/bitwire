//! One fake session: each event is one step, taken when it is asked for.
//! Metadata first when the job has none, then a piece a stand-in peer
//! asked for, else one piece fetched per event, best priority and lowest
//! index first, each followed by its stats; then `Finished`, then uploads
//! while the script has any. A rate of 0 holds that direction, and each
//! event then is stats. A private torrent's session moves only once it
//! was given peers.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use bw_core::job::JobErrorKind;
use bw_core::ports::{
    AdapterFailure, MAX_ADDED_PEERS, Retry, StoragePort, SwarmEvent, SwarmJob, SwarmSession, SwarmStats,
};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout};
use bytes::Bytes;

use super::fetch::Fetch;
use super::{Records, Seeded, Told, lock};

pub(crate) type Rates = (Option<u64>, Option<u64>);

/// What a session is joined to.
pub(crate) struct Context {
    pub seeded: Arc<Seeded>,
    pub storage: Arc<dyn StoragePort>,
    pub records: Records,
}

/// What the core told the session since it joined.
pub(super) struct Settings {
    pub priorities: Vec<FilePriority>,
    pub rates: Rates,
    pub has_peers: bool,
}

pub(crate) struct FakeSession {
    pub(super) job: SwarmJob,
    pub(super) context: Context,
    pub(super) layout: Option<PartStoreLayout>,
    pub(super) settings: Mutex<Settings>,
    pub(super) corrupted: HashSet<u32>,
    pub(super) in_flight: Option<Fetch>,
    pub(super) stats: SwarmStats,
    pub(super) verified: u32,
    pub(super) has_stats_due: bool,
    has_metadata: bool,
    has_finished: bool,
    pub(super) has_failed: bool,
}

impl FakeSession {
    pub fn new(job: SwarmJob, context: Context) -> Self {
        let rates = (job.down, job.up);
        record(&context.records, &job, |told| {
            told.joins += 1;
            told.is_live = true;
            told.rates.push(rates);
            told.priorities.push(job.priorities.clone());
        });
        let stats = SwarmStats {
            peers: context.seeded.script.peers,
            seeds: context.seeded.script.seeds,
            ..SwarmStats::default()
        };
        let settings = Settings {
            priorities: job.priorities.clone(),
            rates,
            has_peers: false,
        };
        Self {
            layout: job.torrent.as_deref().map(PartStoreLayout::of),
            settings: Mutex::new(settings),
            job,
            context,
            corrupted: HashSet::new(),
            in_flight: None,
            stats,
            verified: 0,
            has_stats_due: false,
            has_metadata: false,
            has_finished: false,
            has_failed: false,
        }
    }

    pub(super) fn settings(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().expect("session lock")
    }

    async fn step(&mut self) -> Option<SwarmEvent> {
        if std::mem::take(&mut self.has_stats_due) {
            return Some(SwarmEvent::Stats(self.stats));
        }
        if self.has_failed || !self.can_reach_peers() {
            return None;
        }
        let Some(torrent) = self.job.torrent.clone() else {
            return self.metadata();
        };
        if let Some(event) = self.serve(&torrent).await {
            return Some(event);
        }
        if let Some(event) = self.fail_if_scripted() {
            return Some(event);
        }
        if let Some(piece) = self.next_piece(&torrent) {
            return Some(self.fetch_or_hold(&torrent, piece).await);
        }
        if !std::mem::replace(&mut self.has_finished, true) {
            return Some(SwarmEvent::Finished);
        }
        self.upload()
    }

    /// Whether the session has peers: ones it was given, or for a torrent
    /// that is not private, ones it finds itself.
    fn can_reach_peers(&self) -> bool {
        if self.settings().has_peers {
            return true;
        }
        let is_public = !self.context.seeded.torrent.is_private();
        if is_public {
            record(&self.context.records, &self.job, |told| {
                told.has_discovered = true
            });
        }
        is_public
    }

    fn metadata(&mut self) -> Option<SwarmEvent> {
        let script = &self.context.seeded.script;
        let is_due = !self.has_metadata && !script.withholds_metadata;
        self.has_metadata = true;
        let mut info = self.context.seeded.torrent.info_bytes().to_vec();
        if script.sends_wrong_metadata {
            info[1] ^= 1;
        }
        is_due.then(|| SwarmEvent::Metadata(Bytes::from(info)))
    }

    fn fail_if_scripted(&mut self) -> Option<SwarmEvent> {
        let after = self.context.seeded.script.fail_after?;
        if self.verified < after {
            return None;
        }
        self.has_failed = true;
        let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "every peer left");
        Some(SwarmEvent::Failed(failure.into()))
    }

    /// The piece in flight, else the best one wanted.
    fn next_piece(&self, torrent: &Metainfo) -> Option<u32> {
        match &self.in_flight {
            Some(fetch) => Some(fetch.piece),
            None => self.wanted(torrent),
        }
    }

    async fn fetch_or_hold(&mut self, torrent: &Metainfo, piece: u32) -> SwarmEvent {
        if self.settings().rates.0 == Some(0) {
            return self.held();
        }
        self.fetch(torrent, piece).await
    }

    /// Stats of a session a rate of 0 holds.
    pub(super) fn held(&mut self) -> SwarmEvent {
        self.stats.download_rate = 0;
        self.stats.upload_rate = 0;
        SwarmEvent::Stats(self.stats)
    }

    fn upload(&mut self) -> Option<SwarmEvent> {
        let up = self.settings().rates.1;
        let amount = self
            .context
            .seeded
            .script
            .upload_per_event
            .min(up.unwrap_or(u64::MAX));
        if amount == 0 {
            return None;
        }
        self.stats.uploaded += amount;
        self.stats.upload_rate = amount;
        self.stats.download_rate = 0;
        Some(SwarmEvent::Stats(self.stats))
    }
}

pub(super) fn record(records: &Records, job: &SwarmJob, change: impl FnOnce(&mut Told)) {
    change(lock(records).told.entry(job.job).or_default());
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
        self.settings().rates = (down, up);
        record(&self.context.records, &self.job, |told| {
            told.rates.push((down, up))
        });
    }

    fn set_file_priorities(&self, priorities: &[FilePriority]) {
        self.settings().priorities = priorities.to_vec();
        record(&self.context.records, &self.job, |told| {
            told.priorities.push(priorities.to_vec())
        });
    }

    fn add_peers(&self, peers: &[SocketAddr]) {
        let taken = &peers[..peers.len().min(MAX_ADDED_PEERS)];
        if !taken.is_empty() {
            self.settings().has_peers = true;
        }
        record(&self.context.records, &self.job, |told| {
            told.peers.extend_from_slice(taken)
        });
    }

    async fn leave(self: Box<Self>) {
        let parts = self.job.parts.iter().flatten().chain(&self.job.part_store);
        for part in parts {
            // A part that cannot flush failed a write, which was reported.
            self.context.storage.flush(part).await.ok();
        }
    }
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        record(&self.context.records, &self.job, |told| told.is_live = false);
    }
}
