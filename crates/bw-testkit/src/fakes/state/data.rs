use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use bw_core::add_key::{AddKey, Fingerprint, HeldKey};
use bw_core::checksum::Checksum;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::ports::{
    FileState, FileWork, HostProfile, JobBelongings, JobContent, JobPlacement, JobRecord, QueueRecord,
    RemovalWork, ResourceRecord, SealedContext, StateError, StateErrorKind, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::torrent::{FilePriority, TorrentProgress, TorrentRecord};

use super::super::log::MemoryLog;

#[derive(Clone, Debug, Default)]
pub(super) struct Data {
    pub(super) queues: Vec<QueueRecord>,
    /// Shared with the copy each commit makes, so a commit costs as its
    /// writes do, not as every job does.
    pub(super) jobs: HashMap<JobId, Arc<JobRecord>>,
    pub(super) resources: Vec<ResourceRecord>,
    pub(super) maps: HashMap<ResourceId, Vec<u8>>,
    pub(super) settings: HashMap<String, String>,
    pub(super) hosts: HashMap<String, HostProfile>,
    pub(super) contexts: HashMap<JobId, SealedContext>,
    pub(super) responses: HashMap<JobId, ProbeResponse>,
    pub(super) torrents: HashMap<JobId, TorrentRecord>,
    pub(super) progress: HashMap<JobId, TorrentProgress>,
    pub(super) log: MemoryLog,
    pub(super) removal_work: BTreeMap<JobId, (u32, RemovalWork)>,
    pub(super) add_keys: BTreeMap<AddKey, (JobId, Fingerprint)>,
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
    pub(super) fn belongings(&self, job: JobId) -> JobBelongings {
        let resources: Vec<ResourceRecord> =
            self.resources.iter().filter(|r| r.job == job).cloned().collect();
        let maps = resources
            .iter()
            .filter_map(|r| Some((r.id, self.maps.get(&r.id)?.clone())));
        JobBelongings {
            job,
            segment_maps: maps.collect(),
            resources,
            request_context: self.contexts.get(&job).cloned(),
            last_response: self.responses.get(&job).cloned(),
            torrent: self.torrents.get(&job).cloned(),
            torrent_progress: self.progress.get(&job).cloned(),
            log: self.log.of_job(job, None).entries,
        }
    }

    pub(super) fn apply(&mut self, write: StateWrite) -> Result<(), StateError> {
        match write {
            StateWrite::PutQueue(queue) => put(&mut self.queues, queue.clone(), |q| q.id == queue.id),
            StateWrite::DeleteQueue(id) => self.delete_queue(id)?,
            StateWrite::PutJob(job) => self.put_job(*job)?,
            StateWrite::PutChecksums { job, checksums } => self.put_checksums(job, checksums)?,
            StateWrite::PutRequestContext { job, sealed } => self.put_context(job, sealed)?,
            StateWrite::DeleteRequestContext(job) => drop(self.contexts.remove(&job)),
            StateWrite::PutLastResponse { job, response } => self.put_response(job, response)?,
            StateWrite::DeleteLastResponse(job) => drop(self.responses.remove(&job)),
            StateWrite::PutTorrent { job, torrent } => self.put_torrent(job, *torrent)?,
            StateWrite::PutTorrentProgress { job, progress } => self.put_progress(job, *progress)?,
            StateWrite::PutTorrentPriorities { job, priorities } => self.put_priorities(job, priorities)?,
            StateWrite::DeleteJob(id) => self.delete_job(id),
            StateWrite::AppendLog { job, entry } => {
                self.has_job(job).map(|()| self.log.append(job, entry))?
            }
            StateWrite::PutLog { job, entries } => self.has_job(job).map(|()| self.log.put(job, entries))?,
            StateWrite::PutResource(resource) => self.put_resource(resource)?,
            StateWrite::PutSegmentMap { resource, map } => self.put_map(resource, map)?,
            StateWrite::PutSetting { key, value } => {
                self.settings.insert(key, value);
            }
            StateWrite::DeleteSetting(key) => drop(self.settings.remove(&key)),
            StateWrite::PutAddKey {
                job,
                key,
                fingerprint,
            } => self.put_add_key(job, key, fingerprint)?,
            StateWrite::PutRemovalWork(work) => drop(self.removal_work.insert(work.job, (0, work))),
            StateWrite::SetRemovalFile { job, ordinal, state } => self.set_removal_file(job, ordinal, state),
            StateWrite::DeleteRemovalWork(job) => drop(self.removal_work.remove(&job)),
            StateWrite::RefuseRemovalWork(job) => self.refuse_removal_work(job),
            StateWrite::PutHostProfile { host, profile } => {
                self.hosts.insert(host, profile);
            }
        }
        Ok(())
    }

    fn put_resource(&mut self, resource: ResourceRecord) -> Result<(), StateError> {
        self.has_job(resource.job)?;
        put(&mut self.resources, resource.clone(), |r| r.id == resource.id);
        Ok(())
    }

    fn put_map(&mut self, resource: ResourceId, map: Vec<u8>) -> Result<(), StateError> {
        self.resources
            .iter()
            .find(|r| r.id == resource)
            .ok_or_else(|| missing("resource"))?;
        self.maps.insert(resource, map);
        Ok(())
    }

    fn set_removal_file(&mut self, job: JobId, ordinal: u32, state: FileState) {
        let work = self.removal_work.get_mut(&job).map(|(_, row)| &mut row.work);
        if let Some(FileWork::Torrent { files, .. }) = work
            && let Some(file) = files.get_mut(ordinal as usize)
        {
            file.state = state;
        }
    }

    fn refuse_removal_work(&mut self, job: JobId) {
        if let Some((attempts, _)) = self.removal_work.get_mut(&job) {
            *attempts += 1;
        }
    }

    fn delete_queue(&mut self, id: QueueId) -> Result<(), StateError> {
        if self.jobs.values().any(|job| job.queue == id) {
            return Err(missing("queue that no job is in"));
        }
        self.queues.retain(|queue| queue.id != id);
        Ok(())
    }

    fn put_torrent(&mut self, job: JobId, mut torrent: TorrentRecord) -> Result<(), StateError> {
        self.has_job(job)?;
        if let Some(stored) = self.torrents.remove(&job) {
            torrent.priorities = stored.priorities;
        }
        self.torrents.insert(job, torrent);
        Ok(())
    }

    fn put_progress(&mut self, job: JobId, progress: TorrentProgress) -> Result<(), StateError> {
        self.has_job(job)?;
        self.progress.insert(job, progress);
        Ok(())
    }

    fn put_priorities(&mut self, job: JobId, priorities: Vec<FilePriority>) -> Result<(), StateError> {
        let torrent = self.torrents.get_mut(&job).ok_or_else(|| missing("torrent"))?;
        torrent.priorities = priorities;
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
        let stored = self.jobs.get(&job.id);
        let checksums = stored.map(|j| j.content.checksums.clone()).unwrap_or_default();
        // Whether a job is private is its first write's alone, as on disk.
        let is_private_download = stored.map_or(job.placement.is_private_download, |j| {
            j.placement.is_private_download
        });
        let kept = JobRecord {
            content: JobContent {
                checksums: checksums,
                ..job.clone().content
            },
            placement: JobPlacement {
                is_private_download: is_private_download,
                ..job.clone().placement
            },
            ..job
        };
        self.jobs.insert(job.id, Arc::new(kept));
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
        let job = self.jobs.get_mut(&id).ok_or_else(|| missing("job"))?;
        Arc::make_mut(job).content.checksums = checksums;
        Ok(())
    }

    fn put_add_key(&mut self, job: JobId, key: AddKey, fingerprint: Fingerprint) -> Result<(), StateError> {
        self.has_job(job)?;
        if self.add_keys.get(&key).is_some_and(|(holder, _)| *holder != job) {
            return Err(StateError::new(
                StateErrorKind::Taken,
                "another job holds the add key",
            ));
        }
        self.add_keys.retain(|_, (holder, _)| *holder != job);
        self.add_keys.insert(key, (job, fingerprint));
        Ok(())
    }

    pub(super) fn held_keys(&self, keys: &[AddKey]) -> Vec<HeldKey> {
        let distinct: BTreeSet<&AddKey> = keys.iter().collect();
        let held = distinct
            .into_iter()
            .filter_map(|key| Some((key, self.add_keys.get(key)?)));
        held.map(|(key, (job, fingerprint))| HeldKey {
            key: key.clone(),
            job: *job,
            fingerprint: *fingerprint,
        })
        .collect()
    }

    fn has_job(&self, id: JobId) -> Result<(), StateError> {
        let job = self.jobs.get(&id);
        job.map(|_| ()).ok_or_else(|| missing("job"))
    }

    fn delete_job(&mut self, id: JobId) {
        self.jobs.remove(&id);
        self.add_keys.retain(|_, (holder, _)| *holder != id);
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
