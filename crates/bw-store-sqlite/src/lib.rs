//! `StatePort` adapter backed by SQLite (ARCHITECTURE §8.1): one database
//! per engine, WAL mode, `synchronous=NORMAL`, embedded forward-only
//! migrations. Queries run on Tokio's blocking pool.

mod add_keys;
mod by_ids;
mod checksums;
mod codec;
mod counts;
#[cfg(test)]
mod counts_tests;
mod find;
/// The retention pass's queries, public so their plans can be checked.
pub mod history;
mod jobs;
mod kept_options;
mod log;
mod marks;
mod migrate;
mod option_keys;
mod plugin_kv;
#[cfg(test)]
mod plugin_kv_tests;
mod plugin_state;
mod plugins;
mod queries;
mod removal_files;
mod removal_work;
mod responses;
mod scrub;
mod search_index;
mod swarm_options;
mod torrent_hashes;
mod torrents;
mod wal;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::add_key::{AddKey, HeldKey};
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::JobLog;
use bw_core::ports::{
    Ageing, FoundJobs, HistoryCut, HistoryEntry, HostProfile, JobBelongings, JobCounts, JobCursor, JobMatch,
    JobPage, JobQuery, JobRecord, QueueRecord, RemovalWork, ResourceRecord, SealedContext, StateError,
    StateErrorKind, StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{InfoHashes, TorrentProgress, TorrentRecord};
use rusqlite::Connection;

pub use marks::{ENGINE_MARKS, ENGINE_MARKS_AT_V26};
pub use migrate::{current_schema, latest_schema};

/// The engine's state database.
#[derive(Clone, Debug)]
pub struct SqliteStore {
    connection: Arc<Mutex<Connection>>,
    owed: Arc<wal::OwedTruncation>,
}

impl SqliteStore {
    /// Opens or creates the database at `path` and migrates it.
    pub fn open(path: &Path) -> Result<Self, StateError> {
        let connection = Connection::open(path).map_err(codec::state_error)?;
        Self::configure(connection, Some(path))
    }

    /// A private database that vanishes when the store is dropped.
    pub fn in_memory() -> Result<Self, StateError> {
        let connection = Connection::open_in_memory().map_err(codec::state_error)?;
        Self::configure(connection, None)
    }

    fn configure(mut connection: Connection, path: Option<&Path>) -> Result<Self, StateError> {
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;
                 PRAGMA foreign_keys = ON;
                 PRAGMA busy_timeout = 5000;
                 PRAGMA secure_delete = ON;",
            )
            .map_err(codec::state_error)?;
        search_index::register(&connection).map_err(codec::state_error)?;
        kept_options::register(&connection).map_err(codec::state_error)?;
        migrate::migrate(&mut connection, path)?;
        jobs::categorize_unsorted(&mut connection).map_err(codec::state_error)?;
        log::recount(&mut connection).map_err(codec::state_error)?;
        queries::truncate_wal(&connection).map_err(codec::state_error)?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
            owed: Arc::default(),
        })
    }

    /// Where the backup taken before migrating away from `schema` is written.
    pub fn backup_path(path: &Path, schema: u32) -> PathBuf {
        migrate::backup_path(path, schema)
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, StateError> {
        let (connection, owed) = (Arc::clone(&self.connection), Arc::clone(&self.owed));
        let joined = tokio::task::spawn_blocking(move || {
            let mut connection = connection
                .lock()
                .map_err(|_| StateError::new(StateErrorKind::Io, "connection lock poisoned"))?;
            let done = owed.settled(work(&mut connection), &connection);
            done.map_err(codec::state_error)
        })
        .await;
        joined.map_err(|error| StateError::new(StateErrorKind::Io, format!("store task failed: {error}")))?
    }
}

#[async_trait]
impl StatePort for SqliteStore {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), StateError> {
        let owed = Arc::clone(&self.owed);
        self.run(move |connection| queries::commit(connection, writes, &owed))
            .await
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
        self.run(queries::purge).await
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
