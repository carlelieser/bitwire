use crate::api::job::JobErrorView;
use crate::ids::{JobId, QueueId};
use crate::job::State;
use crate::plugin::{PluginChange, PluginId};
use crate::time::Timestamp;

/// Batching, filtering, and resync are the subscribers' concern.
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
        name: String,
        previous: State,
        current: State,
        /// The failure of this change, whatever the job shows by delivery.
        error: Option<JobErrorView>,
        /// Boxed, so every event stays the size of the smaller ones.
        last_error: Option<Box<JobErrorView>>,
        at: Timestamp,
    },
    /// The API layer coalesces these into `job.progress`.
    JobProgress {
        job: JobId,
        completed_bytes: u64,
        total_bytes: Option<u64>,
        bytes_per_second: u64,
        connections: u32,
        verified_bytes: Option<u64>,
    },
    /// `has_moved` means another queue or category, which changes the sidebar's counts.
    JobUpdated {
        job: JobId,
        has_moved: bool,
    },
    QueueChanged {
        queue: QueueId,
    },
    /// Its jobs were moved to the default queue first.
    QueueRemoved {
        queue: QueueId,
    },
    SettingsChanged,
    PluginChanged {
        plugin: PluginId,
        change: PluginChange,
    },
    LimitsChanged,
}

/// Must not block: a slow subscriber loses events rather than slowing the engine.
pub trait EventSink: Send + Sync {
    fn publish(&self, event: DomainEvent);
}
