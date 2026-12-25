//! A state store over [`MemoryState`] that refuses the first batch
//! storing a connection's failure, as a checkpoint whose commit fails
//! once, the first that only clears owed file work, or all after one that
//! completes a job, holds log reads, fails the reads of one setting, or
//! refuses the writes of one.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use bw_core::add_key::{AddKey, HeldKey};
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::log::{JobLog, LogEvent};
use bw_core::ports::{
    Ageing, Committed, FoundJobs, HistoryCut, HistoryEntry, HostProfile, JobBelongings, JobCounts, JobCursor,
    JobMatch, JobPage, JobQuery, JobRecord, QueueRecord, ResourceRecord, SealedContext, StateError,
    StateErrorKind, StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{TorrentProgress, TorrentRecord};
use bw_testkit::fakes::MemoryState;
use tokio::sync::Semaphore;

use super::refused_writes::RefusedWrites;

/// As many log reads as any test makes.
const OPEN: usize = 1 << 20;

pub struct FaultyState {
    inner: Arc<MemoryState>,
    refused_setting: Option<&'static str>,
    is_refusing: AtomicBool,
    has_refused: AtomicBool,
    log_reads: Semaphore,
    is_response_corrupt: bool,
    is_refusing_clear: AtomicBool,
    refused_writes: RefusedWrites,
    death: Option<AtomicBool>,
}

impl FaultyState {
    /// Refuses the first batch that logs a connection's failure.
    pub fn refusing_a_failure_log(inner: Arc<MemoryState>) -> Self {
        Self {
            inner,
            refused_setting: None,
            is_refusing: AtomicBool::new(true),
            has_refused: AtomicBool::new(false),
            log_reads: Semaphore::new(OPEN),
            is_response_corrupt: false,
            is_refusing_clear: AtomicBool::new(false),
            refused_writes: RefusedWrites::default(),
            death: None,
        }
    }

    /// Holds every log read until [`FaultyState::open_log_reads`].
    pub fn holding_log_reads(inner: Arc<MemoryState>) -> Self {
        Self {
            log_reads: Semaphore::new(0),
            ..Self::refusing_setting(inner, "")
        }
    }

    /// Fails every read of the setting `key`, as a database that cannot be
    /// read does.
    pub fn refusing_setting(inner: Arc<MemoryState>, key: &'static str) -> Self {
        Self {
            inner,
            refused_setting: Some(key),
            is_refusing: AtomicBool::new(false),
            has_refused: AtomicBool::new(false),
            log_reads: Semaphore::new(OPEN),
            is_response_corrupt: false,
            is_refusing_clear: AtomicBool::new(false),
            refused_writes: RefusedWrites::default(),
            death: None,
        }
    }

    /// Fails every read of a last response as a stored one that no longer
    /// decodes does.
    pub fn corrupting_last_responses(inner: Arc<MemoryState>) -> Self {
        Self {
            is_response_corrupt: true,
            ..Self::refusing_setting(inner, "")
        }
    }

    /// Refuses the first commit that only clears owed file work, as a
    /// store that fails after the batch's own commit does.
    pub fn refusing_a_clear(inner: Arc<MemoryState>) -> Self {
        Self {
            is_refusing_clear: AtomicBool::new(true),
            ..Self::refusing_setting(inner, "")
        }
    }

    /// Lets the next `passing` commits that write the setting `key` through
    /// and refuses every one after them.
    pub fn refuse_writes_of(&self, key: &'static str, passing: usize) {
        self.refused_writes.refuse(key, passing);
    }

    /// Refuses every commit after the first that completes a job.
    pub fn dying_after_completion(inner: Arc<MemoryState>) -> Self {
        Self {
            death: Some(AtomicBool::new(false)),
            ..Self::refusing_setting(inner, "")
        }
    }

    pub fn has_refused(&self) -> bool {
        self.has_refused.load(Ordering::SeqCst)
    }

    pub fn open_log_reads(&self) {
        self.log_reads.add_permits(OPEN);
    }

    async fn log_read(&self) {
        let permit = self.log_reads.acquire().await.expect("never closed");
        drop(permit);
    }
}

fn logs_a_connection_failure(write: &StateWrite) -> bool {
    matches!(
        write,
        StateWrite::AppendLog { entry, .. } if matches!(entry.event, LogEvent::ConnectionFailed { .. })
    )
}

fn only_clears(writes: &[StateWrite]) -> bool {
    let is_clear = |write: &StateWrite| matches!(write, StateWrite::DeleteRemovalWork(_));
    !writes.is_empty() && writes.iter().all(is_clear)
}

#[async_trait]
impl StatePort for FaultyState {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError> {
        let is_end = writes
            .iter()
            .any(|write| matches!(write, StateWrite::PutJob(job) if job.state == State::Complete));
        // Set by the first commit that completes a job, refusing every later one.
        let death = self.death.as_ref();
        if death.is_some_and(|died| died.fetch_or(is_end, Ordering::SeqCst)) {
            return Err(StateError::new(StateErrorKind::Io, "disk I/O error"));
        }
        let is_refused =
            writes.iter().any(logs_a_connection_failure) && self.is_refusing.load(Ordering::SeqCst);
        let is_clear_refused = only_clears(&writes) && self.is_refusing_clear.swap(false, Ordering::SeqCst);
        if is_clear_refused || self.refused_writes.is_refused(&writes) {
            self.has_refused.store(true, Ordering::SeqCst);
            return Err(StateError::new(StateErrorKind::Io, "disk I/O error"));
        }
        if is_refused {
            self.is_refusing.store(false, Ordering::SeqCst);
            self.has_refused.store(true, Ordering::SeqCst);
            return Err(StateError::new(StateErrorKind::Io, "disk I/O error"));
        }
        self.inner.commit(writes).await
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
        if self.refused_setting == Some(key) {
            return Err(StateError::new(StateErrorKind::Io, "disk I/O error"));
        }
        self.inner.setting(key).await
    }

    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError> {
        if self.is_response_corrupt {
            return Err(StateError::new(
                StateErrorKind::Corrupt,
                format!("stored last response {:?} does not decode", super::SENTINEL),
            ));
        }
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

    async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, StateError> {
        self.inner.id_prefix_lengths(ids).await
    }

    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError> {
        self.inner.count_jobs(filter).await
    }

    async fn job_counts(&self) -> Result<JobCounts, StateError> {
        self.inner.job_counts().await
    }

    async fn held_keys(&self, keys: &[AddKey]) -> Result<Vec<HeldKey>, StateError> {
        self.inner.held_keys(keys).await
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
        self.log_read().await;
        self.inner.job_log(job, after).await
    }

    async fn job_with_log(
        &self,
        job: JobId,
        after: Option<u64>,
    ) -> Result<Option<(JobRecord, JobLog)>, StateError> {
        self.log_read().await;
        self.inner.job_with_log(job, after).await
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

    async fn removal_work(&self, limit: usize) -> Result<Vec<bw_core::ports::RemovalWork>, StateError> {
        self.inner.removal_work(limit).await
    }

    async fn purge(&self) -> Result<(), StateError> {
        self.inner.purge().await
    }
}
