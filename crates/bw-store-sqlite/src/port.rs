//! The store as the engine's `StatePort`.

use async_trait::async_trait;
use bw_core::add_key::{AddKey, HeldKey};
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::JobLog;
use bw_core::ports::{
    Ageing, Committed, FoundJobs, HistoryCut, HistoryEntry, HostProfile, JobBelongings, JobCounts, JobCursor,
    JobMatch, JobPage, JobQuery, JobRecord, QueueRecord, RemovalWork, ResourceRecord, SealedContext,
    StateError, StateErrorKind, StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{InfoHashes, TorrentProgress, TorrentRecord};

use crate::{
    SqliteStore, add_keys, backup_scrub, by_ids, counts, find, history, jobs, log, queries, removal_work,
    responses, torrent_hashes, torrents, wal,
};

#[async_trait]
impl StatePort for SqliteStore {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError> {
        let checkpoint = self
            .run(move |connection| queries::commit(connection, writes))
            .await?;
        Ok(Committed { checkpoint })
    }

    fn folder(&self) -> Option<std::path::PathBuf> {
        self.path.as_deref()?.parent().map(std::path::Path::to_path_buf)
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError> {
        self.run(queries::queues).await
    }

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError> {
        self.run(move |connection| jobs::job(connection, id)).await
    }

    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError> {
        self.run(move |connection| jobs::jobs(connection, queue)).await
    }

    async fn jobs_by_ids(&self, ids: &[JobId]) -> Result<Vec<JobRecord>, StateError> {
        let ids = ids.to_vec();
        self.run(move |connection| by_ids::jobs(connection, &ids)).await
    }

    async fn belongings(&self, ids: &[JobId]) -> Result<Vec<JobBelongings>, StateError> {
        let ids = ids.to_vec();
        self.run(move |connection| by_ids::belongings(connection, &ids))
            .await
    }

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError> {
        self.run(move |connection| queries::resources(connection, job))
            .await
    }

    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError> {
        self.run(move |connection| queries::segment_map(connection, resource))
            .await
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError> {
        let key = key.to_owned();
        self.run(move |connection| queries::setting(connection, &key))
            .await
    }

    async fn history(&self, cut: HistoryCut) -> Result<Vec<HistoryEntry>, StateError> {
        self.run(move |connection| history::history(connection, cut))
            .await
    }

    async fn count_history(&self, cut: HistoryCut) -> Result<u64, StateError> {
        self.run(move |connection| history::count(connection, cut)).await
    }

    async fn highest_completion(&self) -> Result<Option<u64>, StateError> {
        self.run(|connection| history::highest_completion(connection))
            .await
    }

    async fn latest_ageing_start(&self) -> Result<Option<Timestamp>, StateError> {
        self.run(|connection| history::latest_ageing_start(connection))
            .await
    }

    async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, StateError> {
        self.run(move |connection| history::start_ageing(connection, ageing, limit))
            .await
    }

    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError> {
        self.run(move |connection| queries::request_context(connection, job))
            .await
    }

    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError> {
        self.run(move |connection| responses::get(connection, job)).await
    }

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError> {
        let host = host.to_owned();
        self.run(move |connection| queries::host_profile(connection, &host))
            .await
    }

    async fn torrent(&self, job: JobId) -> Result<Option<TorrentRecord>, StateError> {
        self.run(move |connection| torrents::get(connection, job)).await
    }

    async fn torrent_progress(&self, job: JobId) -> Result<Option<TorrentProgress>, StateError> {
        self.run(move |connection| torrents::get_progress(connection, job))
            .await
    }

    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError> {
        let query = of_its_order(query)?;
        self.run(move |connection| find::find(connection, &query)).await
    }

    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError> {
        let query = of_its_order(query)?;
        self.run(move |connection| find::list_jobs(connection, &query))
            .await
    }

    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError> {
        let query = of_its_order(query)?;
        self.run(move |connection| find::list_job_ids(connection, &query))
            .await
    }

    async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, StateError> {
        let ids = ids.to_vec();
        self.run(move |connection| find::id_prefix_lengths(connection, &ids))
            .await
    }

    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError> {
        let filter = filter.clone();
        self.run(move |connection| find::count(connection, &filter)).await
    }

    async fn job_counts(&self) -> Result<JobCounts, StateError> {
        self.run(counts::job_counts).await
    }

    async fn jobs_with_inputs(&self, inputs: &[Locator]) -> Result<Vec<JobRecord>, StateError> {
        let inputs = inputs.to_vec();
        self.run(move |connection| jobs::with_inputs(connection, &inputs))
            .await
    }

    async fn jobs_sharing_hashes(&self, hashes: &[InfoHashes]) -> Result<Vec<JobRecord>, StateError> {
        let hashes = hashes.to_vec();
        self.run(move |connection| torrent_hashes::sharing(connection, &hashes))
            .await
    }

    async fn held_keys(&self, keys: &[AddKey]) -> Result<Vec<HeldKey>, StateError> {
        let keys = keys.to_vec();
        self.run(move |connection| add_keys::held(connection, &keys))
            .await
    }

    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError> {
        self.run(move |connection| log::of_job(connection, job, after))
            .await
    }

    async fn job_with_log(
        &self,
        job: JobId,
        after: Option<u64>,
    ) -> Result<Option<(JobRecord, JobLog)>, StateError> {
        self.run(move |connection| log::with_job(connection, job, after))
            .await
    }

    async fn removal_work(&self, limit: usize) -> Result<Vec<RemovalWork>, StateError> {
        self.run(move |connection| removal_work::first(connection, limit))
            .await
    }

    async fn purge(&self) -> Result<(), StateError> {
        self.run(wal::purge).await
    }

    async fn checkpoint(&self) -> Result<(), StateError> {
        self.run(|connection| wal::truncate_wal(connection)).await
    }

    async fn scrub_backups(&self) -> Result<(), StateError> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        self.run(move |connection| backup_scrub::scrub(connection, &path))
            .await
    }
}

/// `query`, refused when its cursor is of another order.
fn of_its_order(query: &JobQuery) -> Result<JobQuery, StateError> {
    if !query.has_cursor_of_order() {
        return Err(StateError::new(
            StateErrorKind::InvalidQuery,
            "the cursor is of another order",
        ));
    }
    Ok(query.clone())
}
