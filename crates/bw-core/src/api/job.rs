//! Parameters and results of the `job.*` and `engine.status` methods.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::commands::{ConnectionView, Edge, SegmentsView};
use super::select::Selection;
use crate::job::{Failure, PauseReason, State};
use crate::ports::{JobRecord, Probe};

/// The most jobs one `job.list` page holds.
pub const MAX_PAGE: u32 = 1_000;
pub const DEFAULT_PAGE: u32 = 100;

/// A job as clients see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    /// ULID.
    pub id: String,
    pub queue: String,
    pub name: String,
    /// The URL, magnet link, or file the job was added with.
    pub input: String,
    pub state: JobState,
    /// Set when `state` is `paused`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_reason: Option<PausedReason>,
    /// Set when `pausedReason` is `disk_full` and the engine could tell
    /// which volume ran out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_full: Option<DiskFullView>,
    /// Set when `state` is `failed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JobErrorView>,
    /// The folder its files go to, fixed when the job was added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    pub completed_bytes: u64,
    /// The media type the source reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// Whether the download can resume and run segmented; absent until the
    /// source has been probed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_ranges: Option<bool>,
    /// Unix seconds.
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<i64>,
    /// Unix seconds the run in progress began; absent while the job is not running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    /// Unix seconds the next attempt starts; set only when `state` is `waiting`.
    /// A time already past means the attempt is about to start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<i64>,
    /// Seconds spent running, not counting the run in progress.
    #[serde(default)]
    pub elapsed_seconds: u64,
    /// Order among jobs; within a queue, lower starts first.
    #[serde(default)]
    pub position: i64,
    /// Only from `job.get` with `include: ["segments"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segments: Option<SegmentsView>,
    /// Only from `job.get` with `include: ["connections"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connections: Option<Vec<ConnectionView>>,
    /// Only with `include: ["connections"]`: how many connections the job
    /// aims for now; absent unless it is downloading over ranges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_connections: Option<u32>,
    /// Only with `include: ["connections"]`: the connection count learned
    /// for the job's host; absent when none is stored or it expired.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_connection_limit: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JobErrorView {
    /// A job error kind such as `network` or `link_expired` (ARCHITECTURE §9.3).
    pub kind: String,
    /// What the engine said about it; absent when it gave no message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The volume a `disk_full` pause found full.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiskFullView {
    /// The volume's label, else its mount point or drive.
    pub volume: String,
    /// Bytes the download needs beyond what the volume had free; absent
    /// when the size is unknown or the volume had room again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needed_bytes: Option<u64>,
}

/// A job's state on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Starting,
    Resolving,
    Active,
    Waiting,
    Verifying,
    PostProcessing,
    Complete,
    Failed,
    Paused,
}

impl From<State> for JobState {
    fn from(state: State) -> Self {
        match state {
            State::Queued => Self::Queued,
            State::Starting => Self::Starting,
            State::Resolving => Self::Resolving,
            State::Active => Self::Active,
            State::Waiting => Self::Waiting,
            State::Verifying => Self::Verifying,
            State::PostProcessing { .. } => Self::PostProcessing,
            State::Complete => Self::Complete,
            State::Failed(_) => Self::Failed,
            State::Paused { .. } => Self::Paused,
        }
    }
}

/// Why a job is paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PausedReason {
    /// `job.pause`.
    User,
    /// `engine.pauseAll`.
    All,
    /// `queue.pause`.
    Queue,
    DiskFull,
    AdapterDisabled,
    /// A plugin needs answers; `job.answer` resumes the job.
    InputRequired,
}

impl From<PauseReason> for PausedReason {
    fn from(reason: PauseReason) -> Self {
        match reason {
            PauseReason::User => Self::User,
            PauseReason::All => Self::All,
            PauseReason::Queue => Self::Queue,
            PauseReason::DiskFull => Self::DiskFull,
            PauseReason::AdapterDisabled => Self::AdapterDisabled,
            PauseReason::InputRequired => Self::InputRequired,
        }
    }
}

/// Why a paused job waits, or what a failed one failed with.
fn reason(job: &JobRecord) -> (Option<PausedReason>, Option<JobErrorView>) {
    match job.state {
        State::Paused { reason, .. } => (Some(reason.into()), None),
        State::Failed(Failure { kind, .. }) => (
            None,
            Some(JobErrorView {
                kind: kind.name().to_owned(),
                message: job.error_message.clone(),
            }),
        ),
        _ => (None, None),
    }
}

impl From<&JobRecord> for JobView {
    fn from(job: &JobRecord) -> Self {
        let (paused_reason, error) = reason(job);
        Self {
            id: job.id.to_string(),
            queue: job.queue.to_string(),
            name: job.name.clone(),
            input: job.input.to_string(),
            state: job.state.into(),
            paused_reason,
            disk_full: job.disk_full.as_ref().map(|full| DiskFullView {
                volume: full.volume.clone(),
                needed_bytes: full.needed_bytes,
            }),
            error,
            directory: job.directory.as_ref().map(|folder| folder.display().to_string()),
            total_bytes: job.total_bytes,
            completed_bytes: job.completed_bytes,
            mime: job.mime.clone(),
            has_ranges: job.has_ranges,
            created_at: job.created_at.0,
            completed_at: job.completed_at.map(|at| at.0),
            started_at: job.started_at.map(|at| at.0),
            retry_at: job
                .retry_at
                .filter(|_| job.state == State::Waiting)
                .map(|at| at.0),
            elapsed_seconds: job.elapsed_seconds,
            position: job.position,
            segments: None,
            connections: None,
            target_connections: None,
            host_connection_limit: None,
        }
    }
}

/// `job.move`: moves jobs to another queue, among the others, or both;
/// moves none when an id is unknown. The jobs keep their order among
/// themselves. Without `to` or `before`, jobs that change queue go last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MoveParams {
    #[serde(flatten)]
    pub jobs: Selection,
    /// Queue id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    /// First or last of their queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Edge>,
    /// Just before this job; not with `to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
}

/// Results that list jobs: `job.pause`, `job.resume`, `job.move`,
/// `job.retry`, `engine.pauseAll`, `engine.resumeAll`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JobsResult {
    pub jobs: Vec<JobView>,
}

/// `job.remove`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemoveParams {
    #[serde(flatten)]
    pub jobs: Selection,
    /// `true` moves finished files to the Trash and deletes unfinished data;
    /// `false` leaves both. Without it, finished files stay and unfinished
    /// data, which nothing else can open, is deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_data: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemoveResult {
    pub removed: Vec<String>,
}

/// `job.list`: jobs oldest first, a page at a time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListParams {
    /// 1 to 1,000; defaults to 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `nextCursor` from the previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Only jobs whose name or URL has a word starting with every word of this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListResult {
    pub jobs: Vec<JobView>,
    /// Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `job.probe`: what a download of `input` would be, without adding it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProbeParams {
    pub input: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Whether the download can resume and run segmented.
    pub has_ranges: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
}

impl From<&Probe> for ProbeResult {
    fn from(probe: &Probe) -> Self {
        Self {
            size: probe.size,
            has_ranges: probe.has_ranges,
            suggested_name: probe.suggested_name.clone(),
            mime: probe.mime.as_ref().map(ToString::to_string),
        }
    }
}

/// `engine.status`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub version: String,
    /// Jobs holding a queue slot: starting, active, waiting, and finishing.
    pub running_jobs: u32,
    pub queued_jobs: u32,
    pub paused_jobs: u32,
}
