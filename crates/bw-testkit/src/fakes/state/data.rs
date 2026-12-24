//! [`super::MemoryState`]'s records, and how a write changes them.

use std::collections::HashMap;

use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, ResourceId};
use bw_core::ports::{
    HostProfile, JobRecord, QueueRecord, ResourceRecord, SealedContext, StateError, StateErrorKind,
    StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::torrent::{TorrentProgress, TorrentRecord};

use super::super::log::MemoryLog;

#[derive(Clone, Debug, Default)]
pub(super) struct Data {
    pub(super) queues: Vec<QueueRecord>,
    pub(super) jobs: Vec<JobRecord>,
    pub(super) resources: Vec<ResourceRecord>,
    pub(super) maps: HashMap<ResourceId, Vec<u8>>,
    pub(super) settings: HashMap<String, String>,
    pub(super) hosts: HashMap<String, HostProfile>,
    pub(super) contexts: HashMap<JobId, SealedContext>,
    pub(super) responses: HashMap<JobId, ProbeResponse>,
    pub(super) torrents: HashMap<JobId, TorrentRecord>,
    pub(super) progress: HashMap<JobId, TorrentProgress>,
    pub(super) log: MemoryLog,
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
    pub(super) fn apply(&mut self, write: StateWrite) -> Result<(), StateError> {
        match write {
            StateWrite::PutQueue(queue) => put(&mut self.queues, queue.clone(), |q| q.id == queue.id),
            StateWrite::DeleteQueue(id) => {
                if self.jobs.iter().any(|job| job.queue == id) {
                    return Err(missing("queue that no job is in"));
                }
                self.queues.retain(|queue| queue.id != id);
            }
            StateWrite::PutJob(job) => self.put_job(*job)?,
            StateWrite::DeleteRequestContext(job) => drop(self.contexts.remove(&job)),
            StateWrite::DeleteLastResponse(job) => drop(self.responses.remove(&job)),
            StateWrite::DeleteJob(id) => self.delete_job(id),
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
            attached => self.apply_to_job(attached)?,
        }
        Ok(())
    }

    /// A write of what belongs to a job, which needs its job.
    fn apply_to_job(&mut self, write: StateWrite) -> Result<(), StateError> {
        match write {
            StateWrite::PutChecksums { job, checksums } => self.put_checksums(job, checksums),
            StateWrite::PutRequestContext { job, sealed } => self.put_context(job, sealed),
            StateWrite::PutLastResponse { job, response } => self.put_response(job, response),
            StateWrite::PutTorrent { job, torrent } => {
                self.has_job(job)?;
                self.put_torrent(job, *torrent);
                Ok(())
            }
            StateWrite::PutTorrentProgress { job, progress } => {
                self.has_job(job)?;
                self.progress.insert(job, *progress);
                Ok(())
            }
            StateWrite::PutTorrentPriorities { job, priorities } => {
                let torrent = self.torrents.get_mut(&job).ok_or_else(|| missing("torrent"))?;
                torrent.priorities = priorities;
                Ok(())
            }
            StateWrite::AppendLog { job, entry } => self.has_job(job).map(|()| self.log.append(job, entry)),
            StateWrite::PutLog { job, entries } => self.has_job(job).map(|()| self.log.put(job, entries)),
            other => unreachable!("{other:?} does not belong to a job"),
        }
    }

    /// A stored torrent keeps its priorities.
    fn put_torrent(&mut self, job: JobId, mut torrent: TorrentRecord) {
        if let Some(stored) = self.torrents.remove(&job) {
            torrent.priorities = stored.priorities;
        }
        self.torrents.insert(job, torrent);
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
        self.torrents.remove(&id);
        self.progress.remove(&id);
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
