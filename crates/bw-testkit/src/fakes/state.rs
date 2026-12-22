use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::JobLog;
use bw_core::ports::{
    FoundJobs, HostProfile, JobCounts, JobCursor, JobMatch, JobPage, JobQuery, JobRecord, QueueRecord,
    ResourceRecord, SealedContext, StateError, StateErrorKind, StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use tokio::sync::watch;

use super::log::MemoryLog;
use super::{Changes, job_match};

/// Engine state in memory. A commit applies to a copy and swaps it in, so
/// a failed batch changes nothing.
#[derive(Debug, Default)]
pub struct MemoryState {
    data: Mutex<Data>,
    commits: Changes,
    checksum_writes: AtomicUsize,
    job_list_reads: AtomicUsize,
}

#[derive(Clone, Debug, Default)]
struct Data {
    queues: Vec<QueueRecord>,
    jobs: Vec<JobRecord>,
    resources: Vec<ResourceRecord>,
    maps: HashMap<ResourceId, Vec<u8>>,
    settings: HashMap<String, String>,
    hosts: HashMap<String, HostProfile>,
    contexts: HashMap<JobId, SealedContext>,
    responses: HashMap<JobId, ProbeResponse>,
    log: MemoryLog,
}

fn missing(what: &str) -> StateError {
    StateError::new(StateErrorKind::MissingParent, format!("no such {what}"))
}

fn put<T>(records: &mut Vec<T>, record: T, same: impl Fn(&T) -> bool) {
    match records.iter_mut().find(|existing| same(existing)) {
        Some(existing) => *existing = record,
        None => records.push(record),
    }
}

impl Data {
    fn apply(&mut self, write: StateWrite) -> Result<(), StateError> {
        match write {
            StateWrite::PutQueue(queue) => put(&mut self.queues, queue.clone(), |q| q.id == queue.id),
            StateWrite::DeleteQueue(id) => {
                if self.jobs.iter().any(|job| job.queue == id) {
                    return Err(missing("queue that no job is in"));
                }
                self.queues.retain(|queue| queue.id != id);
            }
            StateWrite::PutJob(job) => self.put_job(*job)?,
            StateWrite::PutChecksums { job, checksums } => self.put_checksums(job, checksums)?,
            StateWrite::PutRequestContext { job, sealed } => self.put_context(job, sealed)?,
            StateWrite::DeleteRequestContext(job) => drop(self.contexts.remove(&job)),
            StateWrite::PutLastResponse { job, response } => self.put_response(job, response)?,
            StateWrite::DeleteLastResponse(job) => drop(self.responses.remove(&job)),
            StateWrite::DeleteJob(id) => self.delete_job(id),
            StateWrite::AppendLog { job, entry } => {
                self.has_job(job).map(|()| self.log.append(job, entry))?
            }
            StateWrite::PutLog { job, entries } => self.has_job(job).map(|()| self.log.put(job, entries))?,
            StateWrite::PutResource(resource) => {
                self.has_job(resource.job)?;
                put(&mut self.resources, resource.clone(), |r| r.id == resource.id);
            }
            StateWrite::PutSegmentMap { resource, map } => {
                self.resources
                    .iter()
                    .find(|r| r.id == resource)
                    .ok_or_else(|| missing("resource"))?;
                self.maps.insert(resource, map);
            }
            StateWrite::PutSetting { key, value } => {
                self.settings.insert(key, value);
            }
            StateWrite::DeleteSetting(key) => drop(self.settings.remove(&key)),
            StateWrite::PutHostProfile { host, profile } => {
                self.hosts.insert(host, profile);
            }
        }
        Ok(())
    }

    fn put_context(&mut self, job: JobId, sealed: SealedContext) -> Result<(), StateError> {
        self.has_job(job)?;
        self.contexts.insert(job, sealed);
        Ok(())
    }

    fn put_response(&mut self, job: JobId, response: ProbeResponse) -> Result<(), StateError> {
        self.has_job(job)?;
        self.responses.insert(job, response);
        Ok(())
    }

    fn put_job(&mut self, job: JobRecord) -> Result<(), StateError> {
        self.queues
            .iter()
            .find(|q| q.id == job.queue)
            .ok_or_else(|| missing("queue"))?;
        // Checksums are stored by their own write, as on disk.
        let stored = self.jobs.iter().find(|j| j.id == job.id);
        let checksums = stored.map(|j| j.checksums.clone()).unwrap_or_default();
        let id = job.id;
        put(&mut self.jobs, JobRecord { checksums, ..job }, |j| j.id == id);
        Ok(())
    }

    fn put_checksums(&mut self, id: JobId, checksums: Vec<Checksum>) -> Result<(), StateError> {
        let named = checksums.iter().filter_map(|checksum| checksum.resource);
        for resource in named {
            self.resources
                .iter()
                .find(|r| r.id == resource)
                .ok_or_else(|| missing("resource"))?;
        }
        let job = self.jobs.iter_mut().find(|j| j.id == id);
        job.ok_or_else(|| missing("job"))?.checksums = checksums;
        Ok(())
    }

    fn has_job(&self, id: JobId) -> Result<(), StateError> {
        let job = self.jobs.iter().find(|j| j.id == id);
        job.map(|_| ()).ok_or_else(|| missing("job"))
    }

    fn delete_job(&mut self, id: JobId) {
        self.jobs.retain(|job| job.id != id);
        self.contexts.remove(&id);
        self.responses.remove(&id);
        self.log.remove(id);
        let (gone, kept) = std::mem::take(&mut self.resources)
            .into_iter()
            .partition(|r| r.job == id);
        self.resources = kept;
        for resource in gone.iter().map(|r: &ResourceRecord| r.id) {
            self.maps.remove(&resource);
        }
    }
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

    fn read<T>(&self, read: impl FnOnce(&Data) -> T) -> Result<T, StateError> {
        Ok(read(&self.data.lock().expect("state lock")))
    }
}

#[async_trait]
impl StatePort for MemoryState {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), StateError> {
        let mut data = self.data.lock().expect("state lock");
        let mut next = data.clone();
        let is_checksums = |write: &StateWrite| matches!(write, StateWrite::PutChecksums { .. });
        let checksum_writes = writes.iter().filter(|write| is_checksums(write)).count();
        writes.into_iter().try_for_each(|write| next.apply(write))?;
        *data = next;
        self.checksum_writes.fetch_add(checksum_writes, Ordering::SeqCst);
        drop(data);
        self.commits.report();
        Ok(())
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError> {
        self.read(|data| {
            let mut queues = data.queues.clone();
            queues.sort_by_key(|queue| (queue.position, queue.id));
            queues
        })
    }

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError> {
        self.read(|data| data.jobs.iter().find(|job| job.id == id).cloned())
    }

    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError> {
        self.job_list_reads.fetch_add(1, Ordering::SeqCst);
        self.read(|data| {
            let mut jobs: Vec<JobRecord> = data
                .jobs
                .iter()
                .filter(|job| queue.is_none_or(|q| job.queue == q))
                .cloned()
                .collect();
            jobs.sort_by_key(|job| (job.position, job.id));
            jobs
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

    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError> {
        self.read(|data| data.contexts.get(&job).cloned())
    }

    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError> {
        self.read(|data| data.responses.get(&job).cloned())
    }

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError> {
        self.read(|data| data.hosts.get(host).copied())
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
            let record = data.jobs.iter().find(|record| record.id == job).cloned();
            record.map(|record| (record, data.log.of_job(job, after)))
        })
    }

    async fn purge(&self) -> Result<(), StateError> {
        Ok(())
    }

    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError> {
        of_its_order(query)?;
        self.job_list_reads.fetch_add(1, Ordering::SeqCst);
        self.read(|data| {
            let jobs = job_match::page(&data.jobs, query);
            let next = jobs.last().map(|job| JobCursor::after(job, query.order));
            FoundJobs { jobs, next }
        })
    }

    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError> {
        of_its_order(query)?;
        self.job_list_reads.fetch_add(1, Ordering::SeqCst);
        self.read(|data| job_match::listed(&data.jobs, query))
    }

    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError> {
        let page = self.list_jobs(query).await?;
        Ok(job_match::as_ids(page, query.order))
    }

    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError> {
        self.read(|data| job_match::count(&data.jobs, filter))
    }

    async fn job_counts(&self) -> Result<JobCounts, StateError> {
        self.read(|data| JobCounts::of(&data.jobs))
    }

    async fn jobs_with_inputs(&self, inputs: &[Locator]) -> Result<Vec<JobRecord>, StateError> {
        self.read(|data| {
            let mut jobs: Vec<JobRecord> = data
                .jobs
                .iter()
                .filter(|job| inputs.contains(&job.input))
                .cloned()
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
