//! The real store, whose checkpoints, purges and backup scrubs a test can
//! make fail, as another program reading the database or a full disk
//! would, and whose commits' checkpoints it can report as busy or failed,
//! and which tells each setting it has read. Everything else goes to the
//! store as it is.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use bw_core::add_key::{AddKey, HeldKey};
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::JobLog;
use bw_core::ports::{
    Ageing, Checkpoint, Committed, FoundJobs, HistoryCut, HistoryEntry, HostProfile, JobBelongings,
    JobCounts, JobCursor, JobMatch, JobPage, JobQuery, JobRecord, QueueRecord, RemovalWork, ResourceRecord,
    SealedContext, StateError, StateErrorKind, StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{InfoHashes, TorrentProgress, TorrentRecord};
use bw_store_sqlite::SqliteStore;
use tokio::sync::watch;

pub struct FlakyStore {
    inner: SqliteStore,
    failing_checkpoints: AtomicUsize,
    is_purge_failing: AtomicBool,
    is_scrub_failing: AtomicBool,
    reported_checkpoint: Mutex<Option<Checkpoint>>,
    read_settings: watch::Sender<Vec<String>>,
}

impl FlakyStore {
    pub fn new(inner: SqliteStore) -> Self {
        Self {
            inner,
            failing_checkpoints: AtomicUsize::new(0),
            is_purge_failing: AtomicBool::new(false),
            is_scrub_failing: AtomicBool::new(false),
            reported_checkpoint: Mutex::new(None),
            read_settings: watch::Sender::new(Vec::new()),
        }
    }

    /// Reports `checkpoint` for each commit whose checkpoint ran, as a
    /// reader holding the log or a failing disk would leave it; the
    /// commit itself is stored as it is.
    pub fn report_checkpoints(&self, checkpoint: Checkpoint) {
        *self.reported_checkpoint.lock().expect("reported") = Some(checkpoint);
    }

    /// The key of each setting read so far, in order, told as each read
    /// returns, in the task that read it.
    pub fn read_settings(&self) -> watch::Receiver<Vec<String>> {
        self.read_settings.subscribe()
    }

    /// Fails the next `count` checkpoints; `usize::MAX`, every one.
    pub fn fail_checkpoints(&self, count: usize) {
        self.failing_checkpoints.store(count, Ordering::SeqCst);
    }

    pub fn fail_purges(&self, is_failing: bool) {
        self.is_purge_failing.store(is_failing, Ordering::SeqCst);
    }

    pub fn fail_backup_scrubs(&self, is_failing: bool) {
        self.is_scrub_failing.store(is_failing, Ordering::SeqCst);
    }

    fn takes_a_failure(&self) -> bool {
        let take = |count: usize| count.checked_sub(1);
        self.failing_checkpoints
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, take)
            .is_ok()
    }
}

fn refused(operation: &str) -> StateError {
    StateError::new(StateErrorKind::Io, format!("{operation}: the database is busy"))
}

#[async_trait]
impl StatePort for FlakyStore {
    async fn checkpoint(&self) -> Result<(), StateError> {
        if self.takes_a_failure() {
            return Err(refused("checkpoint"));
        }
        self.inner.checkpoint().await
    }

    async fn purge(&self) -> Result<(), StateError> {
        if self.is_purge_failing.load(Ordering::SeqCst) {
            return Err(refused("purge"));
        }
        self.inner.purge().await
    }

    async fn scrub_backups(&self) -> Result<(), StateError> {
        if self.is_scrub_failing.load(Ordering::SeqCst) {
            return Err(refused("backup scrub"));
        }
        self.inner.scrub_backups().await
    }

    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError> {
        let committed = self.inner.commit(writes).await?;
        let reported = *self.reported_checkpoint.lock().expect("reported");
        match reported {
            Some(checkpoint) if committed.checkpoint != Checkpoint::NotNeeded => Ok(Committed { checkpoint }),
            _ => Ok(committed),
        }
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError> {
        self.inner.queues().await
    }

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError> {
        self.inner.job(id).await
    }

    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs(queue).await
    }

    async fn jobs_by_ids(&self, ids: &[JobId]) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs_by_ids(ids).await
    }

    async fn belongings(&self, ids: &[JobId]) -> Result<Vec<JobBelongings>, StateError> {
        self.inner.belongings(ids).await
    }

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError> {
        self.inner.resources(job).await
    }

    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError> {
        self.inner.segment_map(resource).await
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError> {
        let read = self.inner.setting(key).await;
        self.read_settings.send_modify(|keys| keys.push(key.to_owned()));
        read
    }

    async fn history(&self, cut: HistoryCut) -> Result<Vec<HistoryEntry>, StateError> {
        self.inner.history(cut).await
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
        self.inner.start_ageing(ageing, limit).await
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

    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError> {
        self.inner.find_jobs(query).await
    }

    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError> {
        self.inner.list_jobs(query).await
    }

    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError> {
        self.inner.list_job_ids(query).await
    }

    async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, StateError> {
        self.inner.id_prefix_lengths(ids).await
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

    async fn jobs_sharing_hashes(&self, hashes: &[InfoHashes]) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs_sharing_hashes(hashes).await
    }

    async fn held_keys(&self, keys: &[AddKey]) -> Result<Vec<HeldKey>, StateError> {
        self.inner.held_keys(keys).await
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

    async fn torrent(&self, job: JobId) -> Result<Option<TorrentRecord>, StateError> {
        self.inner.torrent(job).await
    }

    async fn torrent_progress(&self, job: JobId) -> Result<Option<TorrentProgress>, StateError> {
        self.inner.torrent_progress(job).await
    }

    async fn removal_work(&self, limit: usize) -> Result<Vec<RemovalWork>, StateError> {
        self.inner.removal_work(limit).await
    }
}
