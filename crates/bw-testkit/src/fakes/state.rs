use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::log::JobLog;
use bw_core::ports::{
    HostProfile, JobRecord, QueueRecord, ResourceRecord, SealedContext, StateError, StateErrorKind,
    StatePort, StateWrite,
};
use tokio::sync::watch;

use super::Changes;
use super::log::MemoryLog;

/// Engine state in memory. A commit applies to a copy and swaps it in, so
/// a failed batch changes nothing.
#[derive(Debug, Default)]
pub struct MemoryState {
    data: Mutex<Data>,
    commits: Changes,
    checksum_writes: AtomicUsize,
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
            StateWrite::DeleteRequestContext(job) => {
                self.contexts.remove(&job);
            }
            StateWrite::DeleteJob(id) => self.delete_job(id),
            StateWrite::AppendLog { job, entry } => {
                self.has_job(job).map(|()| self.log.append(job, entry))?
            }
            StateWrite::PutLog { job, entries } => self.has_job(job).map(|()| self.log.put(job, entries))?,
            StateWrite::PutResource(resource) => {
                self.require_job(resource.job)?;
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
        self.require_job(job)?;
        self.contexts.insert(job, sealed);
        Ok(())
    }

    fn require_job(&self, id: JobId) -> Result<(), StateError> {
        let is_known = self.jobs.iter().any(|job| job.id == id);
        if is_known { Ok(()) } else { Err(missing("job")) }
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

/// Lowercase words of `text`, split at anything not alphanumeric.
fn words(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Every query word is a prefix of some word of the job's name or URL.
fn matches(job: &JobRecord, query: &[String]) -> bool {
    let text = words(&format!("{} {}", job.name, locator_text(job)));
    query
        .iter()
        .all(|word| text.iter().any(|candidate| candidate.starts_with(word.as_str())))
}

fn locator_text(job: &JobRecord) -> String {
    match &job.input {
        bw_core::locator::Locator::Url(url) => url.to_string(),
        bw_core::locator::Locator::Magnet(magnet) => magnet.as_str().to_owned(),
        bw_core::locator::Locator::File(path) => path.display().to_string(),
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

    async fn has_request_contexts(&self) -> Result<bool, StateError> {
        self.read(|data| !data.contexts.is_empty())
    }

    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError> {
        self.read(|data| data.contexts.get(&job).cloned())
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

    async fn search(&self, query: &str) -> Result<Vec<JobId>, StateError> {
        let query = words(query);
        self.read(|data| {
            let mut found: Vec<&JobRecord> = data
                .jobs
                .iter()
                .filter(|job| !query.is_empty() && matches(job, &query))
                .collect();
            found.sort_by_key(|job| std::cmp::Reverse((job.created_at, job.id)));
            found.into_iter().map(|job| job.id).collect()
        })
    }
}
