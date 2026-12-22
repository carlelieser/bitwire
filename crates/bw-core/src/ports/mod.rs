//! Interfaces the core depends on; adapters implement them (ARCHITECTURE §6).
//!
//! Ports are used as trait objects, so async methods go through
//! `async_trait`. Further ports (`CredentialPort`, `NotifyPort`,
//! `PowerPort`, `RequestSignerPort`, `PostProcessPort`,
//! `SwarmPort`) are added with their first adapters.

mod clock;
mod events;
mod failure;
mod job_query;
mod net_env;
mod protocol;
mod resolver;
mod state;
mod storage;
mod verify;

pub use clock::ClockPort;
pub use events::{DomainEvent, EventSink};
pub use failure::{AdapterFailure, FailureDetail, InputForm, Retry};
pub use job_query::{JobMatch, JobQuery, SizeRange, TimeRange, search_words};
pub use net_env::NetEnvPort;
pub use protocol::{ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort};
pub use resolver::{Resolution, ResolveError, ResolveRequest, ResolvedResource, ResolverPort, StepRef};
pub use state::{
    DiskFull, HostProfile, JobRecord, QueueRecord, ResourceRecord, StateError, StateErrorKind, StatePort,
    StateWrite,
};
pub use storage::{
    FreeSpace, Preallocate, StorageError, StorageErrorKind, StorageFault, StoragePort, Trashed,
};
pub use verify::{Hasher, SignatureCheck, Signer, VerifyError, VerifyPort};
