use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;

use super::{FoundJobs, JobConflict, JobMatch, JobQuery};
use crate::checksum::Checksum;
use crate::ids::{JobId, QueueId, ResourceId};
use crate::job::State;
use crate::locator::Locator;
use crate::log::{JobLog, LogEntry, LoggedEntry};
use crate::ports::{AuthChallenge, FailureDetail};
use crate::response::ProbeResponse;
use crate::time::Timestamp;
use crate::validator::Validator;

/// Engine state: queues, jobs, resources, segment maps, settings
/// (ARCHITECTURE §8.1). Writes go through [`StatePort::commit`], which
/// applies a batch atomically, so a checkpoint is never half written.
#[async_trait]
pub trait StatePort: Send + Sync {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), StateError>;

    /// Every queue, by position, then oldest first.
    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError>;

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError>;

    /// Jobs by position, then id; optionally those of one queue.
    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError>;

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError>;

    /// The serialized segment map of a resource, as the checkpointer wrote it.
    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError>;

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError>;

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

    /// How many jobs `filter` matches in all.
    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError>;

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

    /// Overwrites what deleted records left behind in the store's files, so
    /// a forgotten job cannot be read back from them (F-7.3).
    async fn purge(&self) -> Result<(), StateError>;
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
    /// last response, and log.
    DeleteJob(JobId),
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

/// A job's request context as it is stored: XChaCha20-Poly1305 ciphertext
/// and its nonce (ARCHITECTURE §5). `Debug` shows only the lengths.
#[derive(Clone, PartialEq, Eq)]
pub struct SealedContext {
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

impl fmt::Debug for SealedContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SealedContext({} byte nonce, {} bytes)",
            self.nonce.len(),
            self.ciphertext.len()
        )
    }
}

/// What the engine learned about one `scheme://host:port` (ARCHITECTURE §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostProfile {
    /// The most connections that still raised throughput.
    pub connections: u16,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueRecord {
    pub id: QueueId,
    pub name: String,
    pub max_active: u16,
    /// Folder for jobs added to the queue without one of their own.
    pub directory: Option<PathBuf>,
    /// `queue.pause`: none of its jobs start until `queue.resume`.
    pub is_paused: bool,
    /// Order among queues; lower is listed first.
    pub position: i64,
    /// Bytes per second its jobs download at most together; `None` is
    /// unlimited (F-2.4).
    pub download_limit: Option<u64>,
}

/// The volume a job found full and how much more room it needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskFull {
    pub volume: String,
    /// `None` when the job's size is unknown, or the volume had room again
    /// by the time it was measured.
    pub needed_bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRecord {
    pub id: JobId,
    pub queue: QueueId,
    pub name: String,
    pub input: Locator,
    pub state: State,
    /// What the engine said about the failure the job is in; `None` in
    /// any other state, or when the failure came without a message.
    pub error_message: Option<String>,
    /// What the failure the job is in was, beyond its kind, when known.
    pub error_detail: Option<FailureDetail>,
    /// How the server asked for the sign-in the job failed for, when it did.
    pub error_challenge: Option<AuthChallenge>,
    /// The revision of the job's sealed request context; its row opens
    /// only under this one.
    pub context_revision: u32,
    /// What a `disk_full` pause ran into; `None` in any other state, or
    /// when the volume could not be read.
    pub disk_full: Option<DiskFull>,
    /// The folder the job's files go to; `None` means `storage.default_dir`.
    pub directory: Option<PathBuf>,
    pub total_bytes: Option<u64>,
    pub completed_bytes: u64,
    /// The media type the last probe reported.
    pub mime: Option<String>,
    /// Whether the last probe found range support, so the download can
    /// resume; `None` until the job has been probed.
    pub has_ranges: Option<bool>,
    pub created_at: Timestamp,
    pub completed_at: Option<Timestamp>,
    /// When the run in progress began; `None` while the job holds no queue slot.
    pub started_at: Option<Timestamp>,
    /// When the next attempt starts; `Some` only while the job is `Waiting`.
    pub retry_at: Option<Timestamp>,
    /// Seconds spent holding a queue slot in runs that have ended.
    pub elapsed_seconds: u64,
    /// Order among jobs; within a queue, lower starts first.
    pub position: i64,
    /// The digests the file must match, from the user, the server, or a
    /// sidecar file, with what the last verification found (F-4.1).
    pub checksums: Vec<Checksum>,
    /// Downloads started over after a checksum mismatch since the job was
    /// added or last re-downloaded; one is allowed (ARCHITECTURE §7.6).
    pub mismatch_restarts: u32,
    /// The job's own `connections.per_job`; `None` uses the setting.
    pub max_connections: Option<u16>,
    /// The job's own download limit in bytes per second, under its
    /// queue's and the engine's; `None` has none.
    pub download_limit: Option<u64>,
    /// The server's `Content-Digest` was found wrong, so the job no longer
    /// checks responses against it, until it is re-downloaded.
    pub ignores_content_digest: bool,
    /// A response gave a `Content-Digest` worth checking, so the next
    /// attempt asks for pieces from its first request.
    pub has_seen_content_digest: bool,
    /// The id of its category (F-3.3).
    pub category: String,
    /// The person set the category, so the job's name and type no longer change it.
    pub is_category_chosen: bool,
    /// The folder is its category's and follows the category until the
    /// file is first named.
    pub is_folder_by_category: bool,
    /// Another job's download replaced this finished job's file: removing
    /// it with its data, Open, and Reveal leave the file alone.
    pub is_file_replaced: bool,
    /// What the job does when a file has its name, fixed when it was added.
    pub conflict: JobConflict,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceRecord {
    pub id: ResourceId,
    pub job: JobId,
    pub name: String,
    pub size: Option<u64>,
    /// What a resumed range must still match (ARCHITECTURE §7.3).
    pub validator: Option<Validator>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateErrorKind {
    /// A write refers to a queue, job, or resource that does not exist, or
    /// deletes a queue that jobs are still in.
    MissingParent,
    /// The database was written by a newer engine.
    NewerSchema,
    /// The database's applied migrations, or this engine's, skip a
    /// version, so migrating would leave a change out without saying so.
    SchemaGap,
    /// A stored value no longer decodes; the store is damaged.
    Corrupt,
    /// A read no store can answer: a page after a cursor of another order.
    InvalidQuery,
    Io,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateError {
    pub kind: StateErrorKind,
    pub message: String,
}

impl StateError {
    pub fn new(kind: StateErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for StateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "state store error ({:?}): {}", self.kind, self.message)
    }
}

impl std::error::Error for StateError {}
