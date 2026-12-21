use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::log::{ENTRIES_KEPT, ENTRIES_PER_JOB, JobLog, LogEntry, LogEvent, LoggedEntry};
use bw_core::ports::{
    HostProfile, JobRecord, QueueRecord, ResourceRecord, StateError, StateErrorKind, StatePort, StateWrite,
};
use tokio::sync::watch;

use super::Changes;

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
    /// Every job's log entries, by `seq`.
    log: Vec<(JobId, LoggedEntry)>,
    last_seq: u64,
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
            StateWrite::DeleteJob(id) => self.delete_job(id),
            StateWrite::AppendLog { job, entry } => self.append(job, entry)?,
            StateWrite::PutLog { job, entries } => {
                self.has_job(job)?;
                self.log.extend(entries.into_iter().map(|logged| (job, logged)));
                self.log.sort_by_key(|(_, logged)| logged.seq);
            }
            StateWrite::PutResource(resource) => {
                self.jobs
                    .iter()
                    .find(|j| j.id == resource.job)
                    .ok_or_else(|| missing("job"))?;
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

    /// Appends, then keeps the job's newest [`ENTRIES_PER_JOB`] and the
    /// entries of the newest [`ENTRIES_KEPT`] appends.
    fn append(&mut self, job: JobId, entry: LogEntry) -> Result<(), StateError> {
        self.has_job(job)?;
        self.last_seq += 1;
        let seq = self.last_seq;
        self.log.push((job, LoggedEntry { seq, entry }));
        let kept = self.log.iter().filter(|(owner, _)| *owner == job).count();
        if u64::try_from(kept).unwrap_or(u64::MAX) > ENTRIES_PER_JOB
            && let Some(oldest) = self.log.iter().position(|(owner, _)| *owner == job)
        {
            self.log.remove(oldest);
        }
        let stale = self
            .log
            .partition_point(|(_, logged)| logged.seq + ENTRIES_KEPT <= seq);
        self.log.drain(..stale);
        Ok(())
    }

    fn job_log(&self, job: JobId, after: Option<u64>) -> JobLog {
        let mut entries = self.log.iter().filter(|(owner, _)| *owner == job);
        let has_earlier = entries
            .clone()
            .next()
            .is_some_and(|(_, oldest)| oldest.entry.event != LogEvent::Added);
        JobLog {
            entries: entries
                .by_ref()
                .filter(|(_, logged)| after.is_none_or(|after| logged.seq > after))
                .map(|(_, logged)| logged.clone())
                .collect(),
            has_earlier,
        }
    }

    fn delete_job(&mut self, id: JobId) {
        self.jobs.retain(|job| job.id != id);
        self.log.retain(|(owner, _)| *owner != id);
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

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError> {
        self.read(|data| data.hosts.get(host).copied())
    }

    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError> {
        self.read(|data| data.job_log(job, after))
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
