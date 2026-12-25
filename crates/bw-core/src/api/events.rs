//! Notifications pushed to `events.subscribe` subscribers (ARCHITECTURE §9.4).
//! Each carries `seq`, which counts up per subscription.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::job::{JobErrorView, JobState, JobView};

/// The notification methods; `events.subscribe` filters by these names.
pub const EVENT_KINDS: [&str; 10] = [
    "job.added",
    "job.removed",
    "job.state",
    "job.updated",
    "job.progress",
    "queue.changed",
    "settings.changed",
    "engine.limits",
    "plugin.changed",
    "events.resync",
];

/// The events the engine keeps for each subscriber that has not read them;
/// one that falls further behind is sent `events.resync` (ARCHITECTURE §9.4).
pub const SUBSCRIBER_BUFFER: usize = 1_024;

/// `events.subscribe`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SubscribeParams {
    /// Event names to receive; all of them when absent. `events.resync` is
    /// always delivered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SubscribeResult {
    pub subscription: u64,
}

/// `events.unsubscribe`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnsubscribeParams {
    pub subscription: u64,
}

/// `job.added`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JobEvent {
    pub seq: u64,
    pub job: JobView,
}

/// `job.updated`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobUpdatedEvent {
    pub seq: u64,
    /// The job after the change.
    pub job: JobView,
    /// The change put the job in another queue or category, so the
    /// sidebar's counts changed (`job.counts`). A change of anything else,
    /// a reorder or a new name among them, leaves them as they were. Absent
    /// from an engine that predates it, which reads as false.
    #[serde(default)]
    pub has_moved: bool,
}

/// `job.removed`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JobRemovedEvent {
    pub seq: u64,
    pub id: String,
}

/// `job.state`: one change of a job's state. Each change is told once, in
/// the order it happened, and each `previous` is the `current` of the
/// change before it; a client acts on `name`, `previous`, `current`,
/// `error` and `lastError`, never on the state of `job`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JobStateEvent {
    pub seq: u64,
    pub id: String,
    /// The job's display name at the change, so a client can tell of it
    /// even when the job is gone by the time it is told.
    pub name: String,
    /// The state the job left, as the change recorded it.
    pub previous: JobState,
    /// The state the job entered, as the change recorded it.
    pub current: JobState,
    /// What the change recorded about the failure: present exactly when
    /// `current` is `failed`. Never read it from `job`, which may show a
    /// later state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JobErrorView>,
    /// What the change recorded about the failure the job waits to retry:
    /// present exactly when `current` is `waiting` for a retry after a
    /// failure, as the job's `lastError` is. Never read it from `job`.
    #[serde(default, rename = "lastError", skip_serializing_if = "Option::is_none")]
    pub last_error: Option<JobErrorView>,
    /// The latest view of the job, as it is when the event is sent and not
    /// as it was at the change: a later change may have moved it on. Absent
    /// once the job is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<JobView>,
}

/// `job.progress`: jobs that moved since the last one, coalesced per
/// subscriber every 250 ms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProgressEvent {
    pub seq: u64,
    pub jobs: Vec<JobProgress>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub id: String,
    pub completed_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    pub bytes_per_second: u64,
    /// Open connections; those waiting out a backoff do not count.
    pub connections: u32,
    /// Set while the job is `verifying`: bytes from the start of the file
    /// hashed so far, out of `completedBytes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_bytes: Option<u64>,
}

/// `engine.limits`: the engine's limits in effect, sent when they change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LimitsEvent {
    pub seq: u64,
    /// Download bytes per second; absent is unlimited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download: Option<u64>,
}

/// `events.resync`: events were dropped; re-fetch with `job.list`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResyncEvent {
    pub seq: u64,
}
