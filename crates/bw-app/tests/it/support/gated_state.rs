//! A state store over [`MemoryState`] that can hold one read of a job, or
//! of the queues, after it read the records, so a test can land a change
//! between a read and what the reader does with it, can refuse the
//! batches a test picks, and can fail reads of the queues.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::JobLog;
use bw_core::ports::{
    Ageing, FoundJobs, HistoryCut, HistoryEntry, HostProfile, JobBelongings, JobCounts, JobCursor, JobMatch,
    JobPage, JobQuery, JobRecord, QueueRecord, ResourceRecord, SealedContext, StateError, StateErrorKind,
    StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{TorrentProgress, TorrentRecord};
use bw_testkit::fakes::MemoryState;
use tokio::sync::watch;

use super::within;

type Refusal = Box<dyn Fn(&StateWrite) -> bool + Send + Sync>;

pub struct GatedState {
    pub inner: Arc<MemoryState>,
    is_holding: AtomicBool,
    /// The job whose next read is held, whichever reads come first.
    holding_job: Mutex<Option<JobId>>,
    is_holding_queues: AtomicBool,
    is_holding_history: AtomicBool,
    is_holding_ageing: AtomicBool,
    /// How many jobs each batch that started jobs ageing started.
    ageing: Mutex<Vec<u64>>,
    /// Reads held now.
    held: watch::Sender<usize>,
    is_released: watch::Sender<bool>,
    refused: Mutex<Option<Refusal>>,
    /// Reads of the queues still to fail.
    failing_queues_reads: AtomicUsize,
    /// Reads of jobs and what belongs to them, each counted once.
    job_reads: AtomicUsize,
}

impl GatedState {
    pub fn new(inner: Arc<MemoryState>) -> Self {
        Self {
            inner,
            is_holding: AtomicBool::new(false),
            holding_job: Mutex::new(None),
            is_holding_queues: AtomicBool::new(false),
            is_holding_history: AtomicBool::new(false),
            is_holding_ageing: AtomicBool::new(false),
            ageing: Mutex::default(),
            held: watch::Sender::new(0),
            is_released: watch::Sender::new(false),
            refused: Mutex::new(None),
            failing_queues_reads: AtomicUsize::new(0),
            job_reads: AtomicUsize::new(0),
        }
    }

    /// The next read of a job reads the record, then waits for
    /// [`Self::release`] before it hands it over.
    pub fn hold_next_job_read(&self) {
        self.is_released.send_replace(false);
        self.is_holding.store(true, Ordering::SeqCst);
    }

    /// The next read of `job` reads the record, then waits for
    /// [`Self::release`] before it hands it over.
    pub fn hold_next_read_of(&self, job: JobId) {
        self.is_released.send_replace(false);
        self.holding_job.lock().expect("held job").replace(job);
    }

    /// The next read of the queues reads them, then waits for
    /// [`Self::release`] before it hands them over.
    pub fn hold_next_queues_read(&self) {
        self.is_released.send_replace(false);
        self.is_holding_queues.store(true, Ordering::SeqCst);
    }

    /// How many reads of jobs, their resources, and their belongings
    /// were made so far.
    pub fn job_reads(&self) -> usize {
        self.job_reads.load(Ordering::SeqCst)
    }

    fn count_read(&self) {
        self.job_reads.fetch_add(1, Ordering::SeqCst);
    }

    /// The next read of the jobs past a policy reads them, then waits for
    /// [`Self::release`] before it hands them over; a read of the jobs not
    /// yet ageing goes by.
    pub fn hold_next_history_read(&self) {
        self.is_released.send_replace(false);
        self.is_holding_history.store(true, Ordering::SeqCst);
    }

    /// The next batch that starts jobs ageing does so, then waits for
    /// [`Self::release`] before it says how many.
    pub fn hold_next_ageing(&self) {
        self.is_released.send_replace(false);
        self.is_holding_ageing.store(true, Ordering::SeqCst);
    }

    /// How many jobs each batch that started jobs ageing started, in order.
    pub fn ageing_batches(&self) -> Vec<u64> {
        self.ageing.lock().expect("ageing").clone()
    }

    /// Once a read waits at the hold, within paused time's patience.
    pub async fn read_held(&self) {
        let mut held = self.held.subscribe();
        let reached = within(held.wait_for(|count| *count > 0)).await;
        assert!(reached.is_some(), "no read was ever held");
    }

    pub fn release(&self) {
        self.is_released.send_replace(true);
    }

    /// Refuses, as a failing disk, every batch with a write `is_refused`
    /// picks.
    pub fn refuse_batches_with(&self, is_refused: impl Fn(&StateWrite) -> bool + Send + Sync + 'static) {
        self.refused
            .lock()
            .expect("refusal")
            .replace(Box::new(is_refused));
    }

    /// Stores every batch again.
    pub fn accept_batches(&self) {
        self.refused.lock().expect("refusal").take();
    }

    /// The next `count` reads of the queues fail, as a failing disk.
    pub fn fail_next_queues_reads(&self, count: usize) {
        self.failing_queues_reads.store(count, Ordering::SeqCst);
    }

    fn is_failing_queues_read(&self) -> bool {
        let take_one = |left: usize| left.checked_sub(1);
        let failing = &self.failing_queues_reads;
        failing
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, take_one)
            .is_ok()
    }

    async fn wait_if_held(&self, is_holding: &AtomicBool) {
        if !is_holding.swap(false, Ordering::SeqCst) {
            return;
        }
        self.held.send_modify(|count| *count += 1);
        let mut released = self.is_released.subscribe();
        released
            .wait_for(|is_released| *is_released)
            .await
            .expect("the store outlives its reads");
        self.held.send_modify(|count| *count -= 1);
    }

    fn is_refused(&self, writes: &[StateWrite]) -> bool {
        let refused = self.refused.lock().expect("refusal");
        refused
            .as_ref()
            .is_some_and(|is_refused| writes.iter().any(is_refused))
    }
}

#[async_trait]
impl StatePort for GatedState {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), StateError> {
        if self.is_refused(&writes) {
            return Err(StateError::new(StateErrorKind::Io, "disk I/O error"));
        }
        self.inner.commit(writes).await
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError> {
        if self.is_failing_queues_read() {
            return Err(StateError::new(StateErrorKind::Io, "disk I/O error"));
        }
        let read = self.inner.queues().await;
        self.wait_if_held(&self.is_holding_queues).await;
        read
    }

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError> {
        self.count_read();
        let read = self.inner.job(id).await;
        let is_held = self
            .holding_job
            .lock()
            .expect("held job")
            .take_if(|held| *held == id)
            .is_some();
        if is_held {
            self.is_holding.store(true, Ordering::SeqCst);
        }
        self.wait_if_held(&self.is_holding).await;
        read
    }

    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError> {
        self.count_read();
        self.inner.jobs(queue).await
    }

    async fn jobs_by_ids(&self, ids: &[JobId]) -> Result<Vec<JobRecord>, StateError> {
        self.count_read();
        let read = self.inner.jobs_by_ids(ids).await;
        let is_held = self
            .holding_job
            .lock()
            .expect("held job")
            .take_if(|held| ids.contains(held))
            .is_some();
        if is_held {
            self.is_holding.store(true, Ordering::SeqCst);
        }
        self.wait_if_held(&self.is_holding).await;
        read
    }

    async fn belongings(&self, ids: &[JobId]) -> Result<Vec<JobBelongings>, StateError> {
        self.count_read();
        self.inner.belongings(ids).await
    }

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError> {
        self.count_read();
        self.inner.resources(job).await
    }

    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError> {
        self.count_read();
        self.inner.segment_map(resource).await
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError> {
        self.inner.setting(key).await
    }

    async fn history(&self, cut: HistoryCut) -> Result<Vec<HistoryEntry>, StateError> {
        let read = self.inner.history(cut).await;
        if cut != HistoryCut::Unaged {
            self.wait_if_held(&self.is_holding_history).await;
        }
        read
    }

    async fn count_history(&self, cut: HistoryCut) -> Result<u64, StateError> {
        self.inner.count_history(cut).await
    }

    async fn highest_completion(&self) -> Result<Option<u64>, StateError> {
        self.inner.highest_completion().await
    }

    async fn latest_ageing_start(&self) -> Result<Option<Timestamp>, StateError> {
        self.inner.latest_ageing_start().await
    }

    async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, StateError> {
        let started = self.inner.start_ageing(ageing, limit).await;
        if let Ok(count) = started {
            self.ageing.lock().expect("ageing").push(count);
        }
        self.wait_if_held(&self.is_holding_ageing).await;
        started
    }

    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError> {
        self.inner.request_context(job).await
    }

    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError> {
        self.inner.last_response(job).await
    }

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError> {
        self.inner.host_profile(host).await
    }

    async fn torrent(&self, job: JobId) -> Result<Option<TorrentRecord>, StateError> {
        self.inner.torrent(job).await
    }

    async fn torrent_progress(&self, job: JobId) -> Result<Option<TorrentProgress>, StateError> {
        self.inner.torrent_progress(job).await
    }

    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError> {
        self.inner.find_jobs(query).await
    }

    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError> {
        self.inner.list_jobs(query).await
    }

    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError> {
        self.inner.list_job_ids(query).await
    }

    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError> {
        self.inner.count_jobs(filter).await
    }

    async fn job_counts(&self) -> Result<JobCounts, StateError> {
        self.inner.job_counts().await
    }

    async fn jobs_with_inputs(&self, inputs: &[Locator]) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs_with_inputs(inputs).await
    }

    async fn jobs_sharing_hashes(
        &self,
        hashes: &[bw_core::torrent::InfoHashes],
    ) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs_sharing_hashes(hashes).await
    }

    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError> {
        self.inner.job_log(job, after).await
    }

    async fn job_with_log(
        &self,
        job: JobId,
        after: Option<u64>,
    ) -> Result<Option<(JobRecord, JobLog)>, StateError> {
        self.inner.job_with_log(job, after).await
    }

    async fn removal_work(&self, limit: usize) -> Result<Vec<bw_core::ports::RemovalWork>, StateError> {
        self.inner.removal_work(limit).await
    }

    async fn purge(&self) -> Result<(), StateError> {
        self.inner.purge().await
    }
}
