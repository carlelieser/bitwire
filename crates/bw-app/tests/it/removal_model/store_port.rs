//! The store port of [`ModelStore`]: every call behind the fence, reads of
//! jobs and of the queues past their gates.

use async_trait::async_trait;
use bw_core::add_key::{AddKey, HeldKey};
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::JobLog;
use bw_core::ports::{
    Ageing, Committed, FoundJobs, HistoryCut, HistoryEntry, HostProfile, JobBelongings, JobCounts, JobCursor,
    JobMatch, JobPage, JobQuery, JobRecord, QueueRecord, ResourceRecord, SealedContext, StateError,
    StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{InfoHashes, TorrentProgress, TorrentRecord};

use super::store::ModelStore;

#[async_trait]
impl StatePort for ModelStore {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError> {
        self.commit_now(writes).await
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError> {
        self.queues_read(self.shared.inner.queues()).await
    }

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError> {
        self.read_of(&[id], self.shared.inner.job(id)).await
    }

    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError> {
        self.read(self.shared.inner.jobs(queue)).await
    }

    async fn jobs_by_ids(&self, ids: &[JobId]) -> Result<Vec<JobRecord>, StateError> {
        self.read_of(ids, self.shared.inner.jobs_by_ids(ids)).await
    }

    async fn belongings(&self, ids: &[JobId]) -> Result<Vec<JobBelongings>, StateError> {
        self.read(self.shared.inner.belongings(ids)).await
    }

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError> {
        self.read(self.shared.inner.resources(job)).await
    }

    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError> {
        self.read(self.shared.inner.segment_map(resource)).await
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError> {
        self.read(self.shared.inner.setting(key)).await
    }

    async fn history(&self, cut: HistoryCut) -> Result<Vec<HistoryEntry>, StateError> {
        self.read(self.shared.inner.history(cut)).await
    }

    async fn count_history(&self, cut: HistoryCut) -> Result<u64, StateError> {
        self.read(self.shared.inner.count_history(cut)).await
    }

    async fn highest_completion(&self) -> Result<Option<u64>, StateError> {
        self.read(self.shared.inner.highest_completion()).await
    }

    async fn latest_ageing_start(&self) -> Result<Option<Timestamp>, StateError> {
        self.read(self.shared.inner.latest_ageing_start()).await
    }

    /// Only ageing fields change, which the model does not follow.
    async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, StateError> {
        self.read(self.shared.inner.start_ageing(ageing, limit)).await
    }

    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError> {
        self.read(self.shared.inner.request_context(job)).await
    }

    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError> {
        self.read(self.shared.inner.last_response(job)).await
    }

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError> {
        self.read(self.shared.inner.host_profile(host)).await
    }

    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError> {
        self.read(self.shared.inner.find_jobs(query)).await
    }

    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError> {
        self.read(self.shared.inner.list_jobs(query)).await
    }

    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError> {
        self.read(self.shared.inner.list_job_ids(query)).await
    }

    async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, StateError> {
        self.read(self.shared.inner.id_prefix_lengths(ids)).await
    }

    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError> {
        self.read(self.shared.inner.count_jobs(filter)).await
    }

    async fn job_counts(&self) -> Result<JobCounts, StateError> {
        self.read(self.shared.inner.job_counts()).await
    }

    async fn held_keys(&self, keys: &[AddKey]) -> Result<Vec<HeldKey>, StateError> {
        self.read(self.shared.inner.held_keys(keys)).await
    }

    async fn jobs_with_inputs(&self, inputs: &[Locator]) -> Result<Vec<JobRecord>, StateError> {
        self.read(self.shared.inner.jobs_with_inputs(inputs)).await
    }

    async fn jobs_sharing_hashes(&self, hashes: &[InfoHashes]) -> Result<Vec<JobRecord>, StateError> {
        self.read(self.shared.inner.jobs_sharing_hashes(hashes)).await
    }

    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError> {
        self.read(self.shared.inner.job_log(job, after)).await
    }

    async fn job_with_log(
        &self,
        job: JobId,
        after: Option<u64>,
    ) -> Result<Option<(JobRecord, JobLog)>, StateError> {
        self.read(self.shared.inner.job_with_log(job, after)).await
    }

    async fn torrent(&self, job: JobId) -> Result<Option<TorrentRecord>, StateError> {
        self.read_of(&[job], self.shared.inner.torrent(job)).await
    }

    async fn torrent_progress(&self, job: JobId) -> Result<Option<TorrentProgress>, StateError> {
        self.read_of(&[job], self.shared.inner.torrent_progress(job))
            .await
    }

    async fn removal_work(&self, limit: usize) -> Result<Vec<bw_core::ports::RemovalWork>, StateError> {
        self.read(self.shared.inner.removal_work(limit)).await
    }

    async fn purge(&self) -> Result<(), StateError> {
        self.read(self.shared.inner.purge()).await
    }
}
