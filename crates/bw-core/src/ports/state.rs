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

/// Engine state: queues, jobs, resources, segment maps, settings
/// (ARCHITECTURE §8.1). Writes go through [`StatePort::commit`], which
/// applies a batch atomically, so a checkpoint is never half written.
#[async_trait]
pub trait StatePort: Send + Sync {
    /// Stores `writes` in one transaction, and reports what became of the
    /// checkpoint that follows one erasing a sealed request context.
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError>;

    /// `None` for a store kept in memory.
    fn folder(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// Every queue, by position, then oldest first.
    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError>;

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError>;

    /// Jobs by position, then id; optionally those of one queue.
    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError>;

    /// The jobs of `ids` that exist, with their checksums, in the order of
    /// `ids`, in one read whatever their number.
    async fn jobs_by_ids(&self, ids: &[JobId]) -> Result<Vec<JobRecord>, StateError>;

    /// What the store keeps beside the row of each job of `ids` that
    /// exists, in the order of `ids`, in one read.
    async fn belongings(&self, ids: &[JobId]) -> Result<Vec<JobBelongings>, StateError>;

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError>;

    /// The serialized segment map of a resource, as the checkpointer wrote it.
    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError>;

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError>;

    /// The complete jobs `cut` picks, with only what the retention pass
    /// needs of them, oldest first; one without a place in the completion
    /// order is never picked.
    async fn history(&self, cut: HistoryCut) -> Result<Vec<HistoryEntry>, StateError>;

    /// How many jobs [`StatePort::history`] would hand over for `cut`,
    /// counted without reading them.
    async fn count_history(&self, cut: HistoryCut) -> Result<u64, StateError>;

    /// The highest place in the completion order any job holds; `None`
    /// when none holds one.
    async fn highest_completion(&self) -> Result<Option<u64>, StateError>;

    /// The latest time a `Complete` job ages from; `None` when none ages.
    async fn latest_ageing_start(&self) -> Result<Option<Timestamp>, StateError>;

    /// Starts at most `limit` of the jobs [`HistoryCut::Unaged`] picks
    /// that `ageing` takes ageing, in one transaction; says how many it
    /// started.
    async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, StateError>;

    /// The job's request context as stored, sealed; `None` when it has none.
    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError>;

    /// The status and headers of the job's last probe, as stored by
    /// [`StateWrite::PutLastResponse`]; `None` when it has none. Job reads
    /// never load it. A stored value that no longer decodes is an error of
    /// kind [`StateErrorKind::Corrupt`].
    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError>;

    /// What was learned about `host` (`scheme://host:port`), however old.
    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError>;

    /// A page of the jobs `query` matches, with their checksums, in its
    /// order, and the cursor of the page after it.
    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError>;

    /// The page [`find_jobs`](Self::find_jobs) reads and, when
    /// [`JobQuery::has_total`], the total [`count_jobs`](Self::count_jobs)
    /// gives, in one read.
    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError>;

    /// As [`list_jobs`](Self::list_jobs), each job as its id and the key it
    /// sorted at, without reading the jobs.
    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError>;

    /// For each of `ids`, how many leading characters tell that job apart
    /// from every other job (see
    /// [`distinguishing_length`](crate::id_prefix::distinguishing_length)),
    /// read from its two neighbours in the primary key's order, never
    /// walked; an id of no job gets its length as if it were stored.
    async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, StateError>;

    /// How many jobs `filter` matches in all.
    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError>;

    /// How many jobs there are in all, in each state, queue, and category,
    /// in one read, so the counts agree.
    async fn job_counts(&self) -> Result<JobCounts, StateError>;

    /// The jobs whose input is one of `inputs`, by position, then id, with
    /// their checksums.
    async fn jobs_with_inputs(&self, inputs: &[Locator]) -> Result<Vec<JobRecord>, StateError>;

    /// The jobs whose input is a magnet link that shares a hash with one
    /// of `hashes`, by position, then id, with their checksums; found by
    /// an index of the hashes, never by reading every job.
    async fn jobs_sharing_hashes(&self, hashes: &[InfoHashes]) -> Result<Vec<JobRecord>, StateError>;

    /// The keys of `keys` a job holds, each with its job and fingerprint,
    /// in no set order.
    async fn held_keys(&self, keys: &[AddKey]) -> Result<Vec<HeldKey>, StateError>;

    /// The log of a job that exists, oldest first; with `after`, only
    /// entries after that `seq`.
    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError>;

    /// The job with its log as [`StatePort::job_log`] reads it, in one
    /// read, so no commit lands between the two; `None` for no such job.
    async fn job_with_log(
        &self,
        job: JobId,
        after: Option<u64>,
    ) -> Result<Option<(JobRecord, JobLog)>, StateError>;

    /// A torrent job's torrent, as [`StateWrite::PutTorrent`] stored it
    /// with any later [`StateWrite::PutTorrentPriorities`]; `None` for a
    /// job that is not a torrent's.
    async fn torrent(&self, job: JobId) -> Result<Option<TorrentRecord>, StateError>;

    /// What a torrent job has done, as [`StateWrite::PutTorrentProgress`]
    /// stored it; `None` before its first.
    async fn torrent_progress(&self, job: JobId) -> Result<Option<TorrentProgress>, StateError>;

    /// The first `limit` rows of file work removals owe, those the disk
    /// refused fewer times first, then by job id.
    async fn removal_work(&self, limit: usize) -> Result<Vec<RemovalWork>, StateError>;

    /// Overwrites what deleted records left behind in the store's files, so
    /// a forgotten job cannot be read back from them (F-7.3).
    async fn purge(&self) -> Result<(), StateError>;

    /// Copies the write-ahead log into the database and empties it, so the
    /// store's files hold no page a commit replaced; fails when it cannot
    /// finish, as while another program reads the database. A store that
    /// keeps no log has nothing to do.
    async fn checkpoint(&self) -> Result<(), StateError> {
        Ok(())
    }

    /// Clears, in each copy the store took before a migration, the user
    /// name and password of a stored link whose job's own link no longer
    /// holds them, giving that job the job's request context instead, and
    /// deletes each sealed request context the store no longer holds, then
    /// empties and rebuilds the copy. The copies are kept (A-164, #607). A
    /// store that keeps no copies has nothing to do.
    async fn scrub_backups(&self) -> Result<(), StateError> {
        Ok(())
    }
}

/// One change in a [`StatePort::commit`] batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateWrite {
    PutQueue(QueueRecord),
    /// Removes a queue; fails while any job is still in it.
    DeleteQueue(QueueId),
    /// Inserts or replaces a job; its queue must exist. Boxed, since a job
    /// record is much larger than any other write. Its checksums are not
    /// written: `PutChecksums` stores them, so a checkpoint never rewrites them.
    PutJob(Box<JobRecord>),
    /// Replaces a job's checksums, in order; the job, and each resource a
    /// checksum names, must exist.
    PutChecksums {
        job: JobId,
        checksums: Vec<Checksum>,
    },
    /// Inserts or replaces a job's sealed request context; the job must exist.
    PutRequestContext {
        job: JobId,
        sealed: SealedContext,
    },
    /// Removes a job's request context, if it has one.
    DeleteRequestContext(JobId),
    /// Inserts or replaces the redacted response of the job's last probe;
    /// the job must exist.
    PutLastResponse {
        job: JobId,
        response: ProbeResponse,
    },
    /// Removes a job's last response, if it has one.
    DeleteLastResponse(JobId),
    /// Removes a job with its resources, segment maps, request context,
    /// last response, torrent, and log; not the file work its removal owes.
    DeleteJob(JobId),
    /// Gives a job the add key of the row that added it, and that row's
    /// fingerprint. The job must exist and no other job may hold the key;
    /// the key goes with the job, and no later `PutJob` changes it.
    PutAddKey {
        job: JobId,
        key: AddKey,
        fingerprint: Fingerprint,
    },
    /// Inserts or replaces the file work a removal owes a job.
    PutRemovalWork(RemovalWork),
    /// Records how far the work on file `ordinal` of a torrent's owed
    /// work got, if the job owes it (A-113).
    SetRemovalFile {
        job: JobId,
        ordinal: u32,
        state: FileState,
    },
    /// Removes the file work owed a job, if any is, its files' rows too.
    DeleteRemovalWork(JobId),
    /// Counts one more refusal of the file work owed a job, if any is, so
    /// it is read after rows refused fewer times.
    RefuseRemovalWork(JobId),
    /// Adds an entry to the job's log, which must exist, and drops the
    /// oldest rows past the bounds (`ENTRIES_PER_JOB`, `ENTRIES_KEPT`).
    AppendLog {
        job: JobId,
        entry: LogEntry,
    },
    /// Puts back entries a removal took, with their `seq`, and drops the
    /// oldest rows past the bounds.
    PutLog {
        job: JobId,
        entries: Vec<LoggedEntry>,
    },
    /// Inserts a torrent job's torrent, or replaces the stored one but for
    /// its priorities: those change only by `PutTorrentPriorities`, so a
    /// write built from an older record never undoes a selection change.
    /// The job must exist. Boxed, as a torrent may be megabytes long.
    PutTorrent {
        job: JobId,
        torrent: Box<TorrentRecord>,
    },
    /// Inserts or replaces what a torrent job has done, at a checkpoint;
    /// the job must exist. The caller records a piece as verified only
    /// from the swarm port's `durable { pieces }` event, which follows a
    /// flush that covers it, so a crash never leaves a piece counted whose
    /// bytes are not on disk; this write does not check that.
    PutTorrentProgress {
        job: JobId,
        progress: Box<TorrentProgress>,
    },
    /// Replaces a torrent job's file priorities, and nothing else of its
    /// torrent, when its selection changes; its torrent must be stored.
    PutTorrentPriorities {
        job: JobId,
        priorities: Vec<FilePriority>,
    },
    /// Inserts or replaces a resource; its job must exist.
    PutResource(ResourceRecord),
    PutSegmentMap {
        resource: ResourceId,
        map: Vec<u8>,
    },
    PutSetting {
        key: String,
        value: String,
    },
    /// Removes a setting, if it is stored.
    DeleteSetting(String),
    /// Inserts or replaces what was learned about one host.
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
