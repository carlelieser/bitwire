//! [`MemoryState`]: engine state in memory, read as the SQLite store reads it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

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
use bw_core::torrent::{InfoHashes, Magnet, TorrentProgress, TorrentRecord};
use tokio::sync::watch;

use super::{Changes, history, job_match};

mod data;

use data::Data;

/// Engine state in memory. A commit applies to a copy and swaps it in, so
/// a failed batch changes nothing.
#[derive(Debug, Default)]
pub struct MemoryState {
    data: Mutex<Data>,
    pub(super) plugins: Mutex<super::plugin_state::Plugins>,
    commits: Changes,
    checksum_writes: AtomicUsize,
    job_list_reads: AtomicUsize,
    /// Writes that land just after the next listing read.
    after_list: Mutex<Vec<StateWrite>>,
}

impl MemoryState {
    /// Sees every commit that succeeds after this call.
    pub fn commits(&self) -> watch::Receiver<u64> {
        self.commits.subscribe()
    }

    /// How many `PutChecksums` writes committed.
    pub fn checksum_writes(&self) -> usize {
        self.checksum_writes.load(Ordering::SeqCst)
    }

    /// How many reads of several jobs, `jobs` or `find_jobs`, were made.
    pub fn job_list_reads(&self) -> usize {
        self.job_list_reads.load(Ordering::SeqCst)
    }

    /// Commits `writes` just after the next listing read returns, as a
    /// change between two reads of one page would land.
    pub fn after_next_list(&self, writes: Vec<StateWrite>) {
        self.after_list.lock().expect("state lock").extend(writes);
    }

    fn land_after_list(&self) {
        let writes = std::mem::take(&mut *self.after_list.lock().expect("state lock"));
        let mut data = self.data.lock().expect("state lock");
        for write in writes {
            data.apply(write).expect("a write after a listing applies");
        }
    }

    fn read<T>(&self, read: impl FnOnce(&Data) -> T) -> Result<T, StateError> {
        Ok(read(&self.data.lock().expect("state lock")))
    }
}

#[async_trait]
impl StatePort for MemoryState {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError> {
        let mut data = self.data.lock().expect("state lock");
        let mut next = data.clone();
        let is_checksums = |write: &StateWrite| matches!(write, StateWrite::PutChecksums { .. });
        let checksum_writes = writes.iter().filter(|write| is_checksums(write)).count();
        writes.into_iter().try_for_each(|write| next.apply(write))?;
        *data = next;
        self.checksum_writes.fetch_add(checksum_writes, Ordering::SeqCst);
        drop(data);
        self.commits.report();
        Ok(Committed::without_checkpoint())
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError> {
        self.read(|data| {
            let mut queues = data.queues.clone();
            queues.sort_by_key(|queue| (queue.position, queue.id));
            queues
        })
    }

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError> {
        self.read(|data| data.jobs.get(&id).map(|job| JobRecord::clone(job)))
    }

    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError> {
        self.job_list_reads.fetch_add(1, Ordering::SeqCst);
        self.read(|data| {
            let mut jobs: Vec<JobRecord> = data
                .jobs
                .values()
                .filter(|job| queue.is_none_or(|q| job.queue == q))
                .map(|job| JobRecord::clone(job))
                .collect();
            jobs.sort_by_key(|job| (job.position, job.id));
            jobs
        })
    }

    async fn jobs_by_ids(&self, ids: &[JobId]) -> Result<Vec<JobRecord>, StateError> {
        self.job_list_reads.fetch_add(1, Ordering::SeqCst);
        self.read(|data| {
            let found = ids.iter().filter_map(|id| data.jobs.get(id));
            found.map(|job| JobRecord::clone(job)).collect()
        })
    }

    async fn belongings(&self, ids: &[JobId]) -> Result<Vec<JobBelongings>, StateError> {
        self.read(|data| {
            let existing = ids.iter().filter(|id| data.jobs.contains_key(id));
            existing.map(|id| data.belongings(*id)).collect()
        })
    }

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError> {
        self.read(|data| data.resources.iter().filter(|r| r.job == job).cloned().collect())
    }

    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError> {
        self.read(|data| data.maps.get(&resource).cloned())
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError> {
        self.read(|data| data.settings.get(key).cloned())
    }

    async fn history(&self, cut: HistoryCut) -> Result<Vec<HistoryEntry>, StateError> {
        self.read(|data| history::history(&data.jobs, cut))
    }

    async fn count_history(&self, cut: HistoryCut) -> Result<u64, StateError> {
        let counted = self.read(|data| history::history(&data.jobs, cut).len())?;
        Ok(u64::try_from(counted).unwrap_or(u64::MAX))
    }

    async fn highest_completion(&self) -> Result<Option<u64>, StateError> {
        self.read(|data| data.jobs.values().filter_map(|job| job.completion).max())
    }

    async fn latest_ageing_start(&self) -> Result<Option<Timestamp>, StateError> {
        self.read(|data| history::latest_ageing_start(&data.jobs))
    }

    async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, StateError> {
        let mut data = self.data.lock().expect("state lock");
        let started = history::start_ageing(&mut data.jobs, ageing, limit);
        drop(data);
        self.commits.report();
        Ok(started)
    }

    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError> {
        self.read(|data| data.contexts.get(&job).cloned())
    }

    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError> {
        self.read(|data| data.responses.get(&job).cloned())
    }

    async fn torrent(&self, job: JobId) -> Result<Option<TorrentRecord>, StateError> {
        self.read(|data| data.torrents.get(&job).cloned())
    }

    async fn torrent_progress(&self, job: JobId) -> Result<Option<TorrentProgress>, StateError> {
        self.read(|data| data.progress.get(&job).cloned())
    }

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError> {
        self.read(|data| data.hosts.get(host).copied())
    }

    async fn held_keys(&self, keys: &[AddKey]) -> Result<Vec<HeldKey>, StateError> {
        self.read(|data| data.held_keys(keys))
    }

    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError> {
        self.read(|data| data.log.of_job(job, after))
    }

    async fn job_with_log(
        &self,
        job: JobId,
        after: Option<u64>,
    ) -> Result<Option<(JobRecord, JobLog)>, StateError> {
        self.read(|data| {
            let record = data.jobs.get(&job).map(|record| JobRecord::clone(record));
            record.map(|record| (record, data.log.of_job(job, after)))
        })
    }

    async fn removal_work(&self, limit: usize) -> Result<Vec<RemovalWork>, StateError> {
        self.read(|data| {
            let mut rows: Vec<_> = data.removal_work.values().collect();
            rows.sort_by_key(|(attempts, row)| (*attempts, row.job));
            rows.into_iter().take(limit).map(|(_, row)| row.clone()).collect()
        })
    }

    async fn purge(&self) -> Result<(), StateError> {
        Ok(())
    }

    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError> {
        of_its_order(query)?;
        self.job_list_reads.fetch_add(1, Ordering::SeqCst);
        self.read(|data| {
            let jobs = job_match::page(data.jobs.values().map(AsRef::as_ref), query);
            let next = jobs.last().map(|job| JobCursor::after(job, query.order));
            FoundJobs { jobs, next }
        })
    }

    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError> {
        of_its_order(query)?;
        self.job_list_reads.fetch_add(1, Ordering::SeqCst);
        let page = self.read(|data| job_match::listed(data.jobs.values().map(AsRef::as_ref), query))?;
        self.land_after_list();
        Ok(page)
    }

    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError> {
        let page = self.list_jobs(query).await?;
        Ok(job_match::as_ids(page, query.order))
    }

    async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, StateError> {
        self.read(|data| {
            let stored: Vec<String> = data.jobs.keys().map(JobId::to_string).collect();
            ids.iter()
                .map(|id| job_match::id_prefix_length(&stored, &id.to_string()))
                .collect()
        })
    }

    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError> {
        self.read(|data| job_match::count(data.jobs.values().map(AsRef::as_ref), filter))
    }

    async fn job_counts(&self) -> Result<JobCounts, StateError> {
        self.read(|data| JobCounts::of(data.jobs.values().map(AsRef::as_ref)))
    }

    async fn jobs_sharing_hashes(&self, hashes: &[InfoHashes]) -> Result<Vec<JobRecord>, StateError> {
        let is_sharing = |job: &&Arc<JobRecord>| {
            let named = match &job.input {
                Locator::Magnet(magnet) => Magnet::parse(magnet.as_str()).ok(),
                _ => None,
            };
            named.is_some_and(|named| {
                hashes
                    .iter()
                    .any(|hashes| hashes.shares_a_hash(&named.info_hashes))
            })
        };
        self.read(|data| {
            let mut jobs: Vec<JobRecord> = data
                .jobs
                .values()
                .filter(is_sharing)
                .map(|job| JobRecord::clone(job))
                .collect();
            jobs.sort_by_key(|job| (job.position, job.id));
            jobs
        })
    }

    async fn jobs_with_inputs(&self, inputs: &[Locator]) -> Result<Vec<JobRecord>, StateError> {
        self.read(|data| {
            let mut jobs: Vec<JobRecord> = data
                .jobs
                .values()
                .filter(|job| inputs.contains(&job.input))
                .map(|job| JobRecord::clone(job))
                .collect();
            jobs.sort_by_key(|job| (job.position, job.id));
            jobs
        })
    }
}

fn of_its_order(query: &JobQuery) -> Result<(), StateError> {
    match query.has_cursor_of_order() {
        true => Ok(()),
        false => Err(StateError::new(
            StateErrorKind::InvalidQuery,
            "the cursor is of another order",
        )),
    }
}
