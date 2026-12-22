use std::fmt;

use crate::ids::{JobId, QueueId};
use crate::job::State;
use crate::time::Timestamp;

/// Something that happened to a job or queue, published to the API layer
/// and notifiers (ARCHITECTURE §9.4). Batching, filtering, and resync are
/// the subscribers' concern, not the publisher's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainEvent {
    JobAdded {
        job: JobId,
        queue: QueueId,
    },
    JobRemoved {
        job: JobId,
    },
    JobState {
        job: JobId,
        previous: State,
        current: State,
        at: Timestamp,
    },
    /// Bytes moved; the API layer coalesces these into `job.progress`.
    JobProgress {
        job: JobId,
        completed_bytes: u64,
        total_bytes: Option<u64>,
        bytes_per_second: u64,
        connections: u32,
        /// While verifying: how many bytes from the start are hashed.
        verified_bytes: Option<u64>,
    },
    /// Name, files, tags, or other metadata changed.
    JobUpdated {
        job: JobId,
    },
    /// Created, renamed, paused, resumed, or given new limits.
    QueueChanged {
        queue: QueueId,
    },
    /// Removed; its jobs moved to the default queue first.
    QueueRemoved {
        queue: QueueId,
    },
    /// `settings.patch` changed the settings in effect.
    SettingsChanged,
    /// The engine's download limit in effect changed.
    LimitsChanged,
    /// Something for the engine's log, which whoever runs the engine keeps.
    Notice(EngineNotice),
}

/// What the engine reports in its log, beside the jobs' own logs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineNotice {
    /// `history.seen` holds text that is not a time, so retention trusts
    /// no time until it has watched the wall clock (FEATURES F-3.4).
    UnreadableSeen { stored: String },
}

impl fmt::Display for EngineNotice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnreadableSeen { stored } => write!(
                formatter,
                "history.seen holds {stored:?}, which is not a time; history ages again after an hour of watching the clock"
            ),
        }
    }
}

/// Publishes domain events. Must not block: implementations buffer, and a
/// slow subscriber loses events rather than slowing the engine.
pub trait EventSink: Send + Sync {
    fn publish(&self, event: DomainEvent);
}
