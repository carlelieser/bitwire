//! Interfaces the core depends on; adapters implement them (ARCHITECTURE §6).
//!
//! Ports are used as trait objects, so async methods go through
//! `async_trait`. Further ports (`NotifyPort`, `PowerPort`,
//! `RequestSignerPort`, `PostProcessPort`) are added with their first
//! adapters.

mod clock;
mod committed;
mod conflict;
mod credentials;
mod drives;
mod events;
mod failure;
mod job_counts;
mod job_query;
mod net_env;
mod plugin_state;
mod plugins;
mod policy;
mod protocol;
mod queued;
mod random;
mod records;
mod removal_work;
mod resolver;
mod state;
mod state_error;
mod storage;
mod swarm;
mod tracker;
mod verify;

pub use clock::ClockPort;
pub use committed::{Checkpoint, Committed};
pub use conflict::JobConflict;
pub use credentials::{CredentialError, CredentialErrorKind, CredentialPort};
pub use drives::{DriveKind, DriveLetter, DrivesPort};
pub use events::{DomainEvent, EventSink};
pub use failure::{AdapterFailure, AuthChallenge, AuthScheme, FailureDetail, InputForm, Retry};
pub use job_counts::JobCounts;
pub use job_query::{
    Direction, FoundJobs, JobCursor, JobMatch, JobOrder, JobPage, JobQuery, SizeRange, SortBy, SortKey,
    TimeRange, checksum_rank,
};
pub use net_env::NetEnvPort;
pub use plugin_state::{
    DisabledReason, KV_ROW_OVERHEAD_BYTES, KvEntry, KvKey, KvLimit, KvListing, KvSet, KvWrite,
    MAX_KV_KEY_BYTES, MAX_KV_LISTED_BYTES, MAX_KV_LISTED_KEYS, MAX_KV_VALUE_BYTES, PluginRecord,
    PluginStatePort, kv_row_bytes,
};
pub use plugins::{Grant, PluginInstall, PluginRefusal, PluginRefusalKind, PluginsPort};
pub use policy::{ManagedPolicy, PolicyError, PolicyPort};
pub use protocol::{ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort};
pub use random::RandomPort;
pub use records::{
    Ageing, DiskFull, HistoryCut, HistoryEntry, HostProfile, JobBelongings, JobRecord, QueueRecord,
    RecordedFailure, ResourceRecord, SealedContext,
};
pub use removal_work::{FileAction, FileState, FileWork, MAX_STARTUP_WORK, RemovalFile, RemovalWork};
pub use resolver::{Resolution, ResolveError, ResolveRequest, ResolvedResource, ResolverPort, StepRef};
pub use state::{StatePort, StateWrite};
pub use state_error::{StateError, StateErrorKind};
pub use storage::{
    Beneath, FileIdentity, FinishedFile, FreeSpace, Preallocate, StorageError, StorageErrorKind,
    StorageFault, StoragePort, Trashed, placed_names,
};
pub use swarm::{MAX_ADDED_PEERS, StoreSlots, SwarmEvent, SwarmJob, SwarmPort, SwarmSession, SwarmStats};
pub use tracker::TrackerPort;
pub use verify::{Hasher, SignatureCheck, Signer, VerifyError, VerifyPort};
