use async_trait::async_trait;

use super::records::{
    Ageing, HistoryCut, HistoryEntry, HostProfile, JobBelongings, JobRecord, QueueRecord, ResourceRecord,
    SealedContext,
};
use super::{
    Committed, FileState, FoundJobs, JobCounts, JobCursor, JobMatch, JobPage, JobQuery, RemovalWork,
    StateError,
};
use crate::add_key::{AddKey, Fingerprint, HeldKey};
use crate::checksum::Checksum;
use crate::ids::{JobId, QueueId, ResourceId};
use crate::locator::Locator;
use crate::log::{JobLog, LogEntry, LoggedEntry};
use crate::response::ProbeResponse;
use crate::time::Timestamp;
use crate::torrent::{FilePriority, InfoHashes, TorrentProgress, TorrentRecord};

/// Writes go through `commit` as one batch, so a checkpoint is never half written.
#[async_trait]
pub trait StatePort: Send + Sync {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError>;

    fn folder(&self) -> Option<std::path::PathBuf> {
        None
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError>;

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError>;

    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError>;

    /// In one read, whatever their number.
    async fn jobs_by_ids(&self, ids: &[JobId]) -> Result<Vec<JobRecord>, StateError>;

    async fn belongings(&self, ids: &[JobId]) -> Result<Vec<JobBelongings>, StateError>;

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError>;

    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError>;

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError>;

    async fn history(&self, cut: HistoryCut) -> Result<Vec<HistoryEntry>, StateError>;

    /// Counted without reading the jobs.
    async fn count_history(&self, cut: HistoryCut) -> Result<u64, StateError>;

    async fn highest_completion(&self) -> Result<Option<u64>, StateError>;

    async fn latest_ageing_start(&self) -> Result<Option<Timestamp>, StateError>;

    async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, StateError>;

    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError>;

    /// Job reads never load it.
    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError>;

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError>;

    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError>;

    /// In one read, so the page and the total agree.
    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError>;

    /// Without reading the jobs.
    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError>;

    /// Read from the id's two neighbours in key order, never walked.
    async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, StateError>;

    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError>;

    /// In one read, so the counts agree.
    async fn job_counts(&self) -> Result<JobCounts, StateError>;

    async fn jobs_with_inputs(&self, inputs: &[Locator]) -> Result<Vec<JobRecord>, StateError>;

    /// Found by an index of the hashes, never by reading every job.
    async fn jobs_sharing_hashes(&self, hashes: &[InfoHashes]) -> Result<Vec<JobRecord>, StateError>;

    async fn held_keys(&self, keys: &[AddKey]) -> Result<Vec<HeldKey>, StateError>;

    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError>;

    /// In one read, so no commit lands between the two.
    async fn job_with_log(
        &self,
        job: JobId,
        after: Option<u64>,
    ) -> Result<Option<(JobRecord, JobLog)>, StateError>;

    /// With any later `PutTorrentPriorities` applied.
    async fn torrent(&self, job: JobId) -> Result<Option<TorrentRecord>, StateError>;

    async fn torrent_progress(&self, job: JobId) -> Result<Option<TorrentProgress>, StateError>;

    /// Rows the disk refused fewer times first.
    async fn removal_work(&self, limit: usize) -> Result<Vec<RemovalWork>, StateError>;

    /// So a forgotten job cannot be read back from the store's files.
    async fn purge(&self) -> Result<(), StateError>;

    /// So the store's files hold no page a commit replaced; fails while another
    /// program reads the database.
    async fn checkpoint(&self) -> Result<(), StateError> {
        Ok(())
    }

    /// Clears from each pre-migration copy the sign-ins and sealed contexts the
    /// store no longer holds. The copies are kept.
    async fn scrub_backups(&self) -> Result<(), StateError> {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateWrite {
    PutQueue(QueueRecord),
    DeleteQueue(QueueId),
    /// Boxed, as a job record is much larger than any other write. Checksums
    /// go through `PutChecksums`, so a checkpoint never rewrites them.
    PutJob(Box<JobRecord>),
    PutChecksums {
        job: JobId,
        checksums: Vec<Checksum>,
    },
    PutRequestContext {
        job: JobId,
        sealed: SealedContext,
    },
    DeleteRequestContext(JobId),
    PutLastResponse {
        job: JobId,
        response: ProbeResponse,
    },
    DeleteLastResponse(JobId),
    /// Not the file work its removal owes.
    DeleteJob(JobId),
    /// The key goes with the job; no later `PutJob` changes it.
    PutAddKey {
        job: JobId,
        key: AddKey,
        fingerprint: Fingerprint,
    },
    PutRemovalWork(RemovalWork),
    SetRemovalFile {
        job: JobId,
        ordinal: u32,
        state: FileState,
    },
    DeleteRemovalWork(JobId),
    /// So it is read after rows refused fewer times.
    RefuseRemovalWork(JobId),
    AppendLog {
        job: JobId,
        entry: LogEntry,
    },
    PutLog {
        job: JobId,
        entries: Vec<LoggedEntry>,
    },
    /// Priorities change only by `PutTorrentPriorities`, so an older record
    /// never undoes a selection. Boxed, as a torrent may be megabytes long.
    PutTorrent {
        job: JobId,
        torrent: Box<TorrentRecord>,
    },
    /// Record a piece only from the swarm's `Durable` event, so a crash never
    /// counts a piece whose bytes are not on disk; not checked here.
    PutTorrentProgress {
        job: JobId,
        progress: Box<TorrentProgress>,
    },
    PutTorrentPriorities {
        job: JobId,
        priorities: Vec<FilePriority>,
    },
    PutResource(ResourceRecord),
    PutSegmentMap {
        resource: ResourceId,
        map: Vec<u8>,
    },
    PutSetting {
        key: String,
        value: String,
    },
    DeleteSetting(String),
    PutHostProfile {
        host: String,
        profile: HostProfile,
    },
}

impl StateWrite {
    pub fn put_job(job: JobRecord) -> Self {
        Self::PutJob(Box::new(job))
    }
}
