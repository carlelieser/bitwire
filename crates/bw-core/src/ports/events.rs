use crate::api::job::JobErrorView;
use crate::ids::{JobId, QueueId};
use crate::job::State;
use crate::plugin::{PluginChange, PluginId};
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
        /// The job's display name at the change.
        name: String,
        previous: State,
        current: State,
        /// What the change recorded about a failure: `Some` exactly when
        /// `current` is failed. It is the failure of that change, whatever
        /// the job shows by the time the event is delivered.
        error: Option<JobErrorView>,
        /// What the change recorded about the failure the job waits to
        /// retry: `Some` exactly when `current` is a wait for a retry
        /// after a failure, as `JobView::last_error` says. Boxed, so every
        /// event stays the size of the smaller ones.
        last_error: Option<Box<JobErrorView>>,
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
    /// Name, files, tags, or other metadata changed. `has_moved` tells
    /// that the job is now in another queue or category, which changes the
    /// sidebar's counts.
    JobUpdated {
        job: JobId,
        has_moved: bool,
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
    /// Installed, removed, turned on or off, regranted, or faulted.
    PluginChanged {
        plugin: PluginId,
        change: PluginChange,
    },
    /// The engine's download limit in effect changed.
    LimitsChanged,
}

/// Publishes domain events. Must not block: implementations buffer, and a
/// slow subscriber loses events rather than slowing the engine.
pub trait EventSink: Send + Sync {
    fn publish(&self, event: DomainEvent);
}
