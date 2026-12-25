//! [`GatedState`]'s reads and writes: each passes to the store it wraps,
//! held, refused, or failed as the test set it up.

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use bw_core::add_key::{AddKey, HeldKey};
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::JobLog;
use bw_core::ports::{
    Ageing, Committed, FoundJobs, HistoryCut, HistoryEntry, HostProfile, JobBelongings, JobCounts, JobCursor,
    JobMatch, JobPage, JobQuery, JobRecord, QueueRecord, ResourceRecord, SealedContext, StateError,
    StateErrorKind, StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{InfoHashes, TorrentProgress, TorrentRecord};

use super::GatedState;

#[async_trait]
impl StatePort for GatedState {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError> {
        if self.is_refused(&writes) {
            return Err(StateError::new(self.refusal_kind(), crate::support::LEAKY_IO));
        }
        self.inner.commit(writes).await
    }

    fn folder(&self) -> Option<std::path::PathBuf> {
        self.data_folder.lock().expect("data folder").clone()
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError> {
        if self.is_failing_queues_read() {
            return Err(StateError::new(StateErrorKind::Io, crate::support::LEAKY_IO));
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
        self.view_read()?;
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
        let read = self.inner.setting(key).await;
        let is_held = self
            .holding_setting
            .lock()
            .expect("held setting")
            .take_if(|held| held == key)
            .is_some();
        let is_holding = AtomicBool::new(is_held);
        self.wait_if_held(&is_holding).await;
        read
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
        self.member_read().await?;
        self.inner.list_jobs(query).await
    }

    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError> {
        self.match_read().await?;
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
        let read = self.inner.jobs_with_inputs(inputs).await;
        self.wait_if_held(&self.is_holding_inputs).await;
        read
    }

    async fn jobs_sharing_hashes(&self, hashes: &[InfoHashes]) -> Result<Vec<JobRecord>, StateError> {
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
