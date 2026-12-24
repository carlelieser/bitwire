//! One fake session: each event is one step, taken when it is asked for.
//! Metadata first when the job has none, then a piece a stand-in peer
//! asked for, else one piece fetched per event, best priority and lowest
//! index first, each followed by its stats; then `Finished`, then uploads
//! while the script has any. A rate of 0 holds that direction, and each
//! event then is stats; a session with nothing else to report sends stats
//! each second of its clock. A session finds peers of its own (DHT, PEX,
//! LSD) only once allowed and while its torrent is not known to be
//! private, from the job's torrent or the metadata it delivered; else it
//! moves only once it was given peers.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use bw_core::job::JobErrorKind;
use bw_core::ports::{
    AdapterFailure, ClockPort, MAX_ADDED_PEERS, Retry, StorageError, StoragePort, SwarmEvent, SwarmJob,
    SwarmSession, SwarmStats,
};
use bw_core::torrent::{FilePriority, Metainfo, SlotTable};
use bytes::Bytes;

use super::fetch::Fetch;
use super::{FakeSwarm, Records, Seeded, Told, lock};

pub(crate) type Rates = (Option<u64>, Option<u64>);

/// What a session is joined to.
pub(crate) struct Context {
    pub seeded: Arc<Seeded>,
    pub storage: Arc<dyn StoragePort>,
    pub records: Records,
    pub clock: Arc<dyn ClockPort>,
}

/// What the core told the session since it joined.
pub(super) struct Settings {
    pub priorities: Vec<FilePriority>,
    pub rates: Rates,
    pub has_peers: bool,
    pub is_discovery_allowed: bool,
}

pub(crate) struct FakeSession {
    pub(super) job: SwarmJob,
    pub(super) context: Context,
    /// The part store's slots, once read from its header.
    pub(super) slots: Option<SlotTable>,
    pub(super) settings: Mutex<Settings>,
    pub(super) corrupted: HashSet<u32>,
    pub(super) in_flight: Option<Fetch>,
    /// Pieces whose fetch stalled, left unfinished.
    pub(super) stalled: HashSet<u32>,
    /// An event to send before any other.
    pub(super) pending: Option<SwarmEvent>,
    /// A piece reported verified whose parts are still to be flushed.
    pub(super) durable_due: Option<u32>,
    pub(super) stats: SwarmStats,
    pub(super) verified: u32,
    pub(super) has_stats_due: bool,
    has_metadata: bool,
    /// The torrent is private, as the job's torrent or the metadata this
    /// session delivered says.
    is_private: bool,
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
            is_discovery_allowed: job.is_discovery_allowed,
        };
        let is_private = job.torrent.as_ref().is_some_and(|torrent| torrent.is_private());
        Self {
            slots: None,
            settings: Mutex::new(settings),
            job,
            context,
            corrupted: HashSet::new(),
            in_flight: None,
            stalled: HashSet::new(),
            pending: None,
            durable_due: None,
            stats,
            verified: 0,
            has_stats_due: false,
            has_metadata: false,
            is_private,
            has_finished: false,
            has_failed: false,
        }
    }

    pub(super) fn settings(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().expect("session lock")
    }

    async fn step(&mut self) -> Option<SwarmEvent> {
        if let Some(event) = self.pending.take() {
            return Some(event);
        }
        if std::mem::take(&mut self.has_stats_due) {
            return Some(SwarmEvent::Stats(self.stats));
        }
        if self.has_failed || !self.can_reach_peers() {
            return None;
        }
        let Some(torrent) = self.job.torrent.clone() else {
            return self.metadata();
        };
        if let Err(event) = self.load_slots(&torrent).await {
            self.has_failed = true;
            return Some(event);
        }
        if let Some(event) = self.make_durable(&torrent).await {
            return Some(event);
        }
        if let Some(event) = self.serve(&torrent).await {
            return Some(event);
        }
        if let Some(event) = self.fail_if_scripted() {
            return Some(event);
        }
        if let Some(piece) = self.next_piece(&torrent) {
            return Some(self.fetch_or_hold(&torrent, piece).await);
        }
        if !self.stalled.is_empty() {
            return None;
        }
        if !std::mem::replace(&mut self.has_finished, true) {
            return Some(SwarmEvent::Finished);
        }
        self.upload()
    }

    /// Whether the session has peers: ones it was given, or ones it finds
    /// itself once allowed, for a torrent not known to be private.
    fn can_reach_peers(&self) -> bool {
        let (has_peers, is_allowed) = {
            let settings = self.settings();
            (settings.has_peers, settings.is_discovery_allowed)
        };
        let is_discovering = is_allowed && !self.is_private;
        record(&self.context.records, &self.job, |told| {
            told.is_discovering = is_discovering;
            told.has_discovered |= is_discovering;
        });
        has_peers || is_discovering
    }

    fn metadata(&mut self) -> Option<SwarmEvent> {
        let script = &self.context.seeded.script;
        let is_due = !self.has_metadata && !script.withholds_metadata;
        self.has_metadata = true;
        self.is_private |= is_due && self.context.seeded.torrent.is_private();
        if self.is_private {
            record(&self.context.records, &self.job, |told| {
                told.is_discovering = false
            });
        }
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
        if let Some(event) = self.step().await {
            return event;
        }
        if self.has_failed {
            return std::future::pending().await;
        }
        self.context.clock.sleep(FakeSwarm::STATS_EVERY).await;
        self.held()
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

    fn allow_discovery(&self) {
        self.settings().is_discovery_allowed = true;
    }

    async fn leave(self: Box<Self>) -> Result<(), StorageError> {
        let parts = self.job.parts.iter().flatten().chain(&self.job.part_store);
        for part in parts {
            self.context.storage.flush(part).await?;
        }
        Ok(())
    }
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        record(&self.context.records, &self.job, |told| told.is_live = false);
    }
}
