mod checksum;
mod log;
mod params;
mod view;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use self::checksum::{ChecksumOriginView, ChecksumStatus, ChecksumView};
pub use self::log::{JobLogView, LogEntryView, MAX_LOG_BYTES};
pub use self::params::{
    DEFAULT_PAGE, JobsResult, ListFields, ListParams, ListResult, ListSort, MAX_IDS, MAX_PAGE, MoveParams,
    ProbeParams, ProbeResult, PublishedChecksum, SortDirection, SortField,
};
use super::commands::{ConnectionView, SegmentsView};
use super::request::RequestView;
use crate::category::FolderKept;
pub use crate::job::{JobState, PauseReason as PausedReason};
use crate::path::ConflictPolicy;
use crate::ports::{AuthChallenge, FailureDetail};
use crate::text_bounds::CutTexts;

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
    /// The failure the job waits to retry: set exactly while `state` is
    /// `waiting` with `retryAt` set after a failed attempt. Absent for a
    /// wait for the network, and for a job stored before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<JobErrorView>,
    /// The folder its files go to, fixed when the job was added; one
    /// category sorting chose follows the category until the file is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// The id of its category (FEATURES F-3.3).
    pub category: String,
    /// The person set the category; otherwise the job's name and media
    /// type give it.
    pub is_category_chosen: bool,
    /// Category sorting left the job in its folder, as its category's
    /// would be too long (ARCHITECTURE §9.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_kept: Option<FolderKept>,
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
    /// The digests the file must match, in the order they were learned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checksums: Vec<ChecksumView>,
    /// The job's own connection limit; absent when it uses `connections.per_job`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_connections: Option<u16>,
    /// The job's own download limit in bytes per second; absent when it
    /// has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_limit: Option<u64>,
    /// What the job does when a file already has its name, fixed when it
    /// was added unless `job.update` changed it.
    pub conflict: ConflictPolicy,
    /// Another job's download replaced this finished job's file: the job no
    /// longer owns the name, so Open, Reveal, and removing it with its data
    /// leave the file alone. Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub file_replaced: bool,
    /// A private download (FEATURES F-7.3), as chosen when it was added.
    /// Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_private: bool,
    /// Only from `job.get` with `include: ["segments"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segments: Option<SegmentsView>,
    /// Only from `job.get` with `include: ["connections"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connections: Option<Vec<ConnectionView>>,
    /// Only from `job.get` with `include: ["request"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<RequestView>,
    /// Only with `include: ["connections"]`: how many connections the job
    /// aims for now; absent unless it is downloading over ranges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_connections: Option<u32>,
    /// Only with `include: ["connections"]`: the connection count learned
    /// for the job's host; absent when none is stored or it expired.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_connection_limit: Option<u32>,
    /// Only from `job.get` with `include: ["log"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<JobLogView>,
    /// Only from `job.list` with `fields: "withPrefix"`: how many leading
    /// characters of `id` tell the job apart from every other job, in any
    /// state and in the history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_prefix_length: Option<u32>,
    /// The texts shown cut to their bound (ARCHITECTURE §9.2): of a job
    /// stored before the bounds, or what a server or the engine wrote.
    /// Absent when none was cut.
    #[serde(default, skip_serializing_if = "CutTexts::is_empty")]
    pub cut: CutTexts,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JobErrorView {
    /// A job error kind such as `network` or `link_expired` (ARCHITECTURE §9.3).
    pub kind: String,
    /// What the engine said about it; absent when it gave no message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// What went wrong beyond the kind, when the engine could tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<FailureDetail>,
    /// How the server asked for a sign-in, for `auth_required`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub challenge: Option<AuthChallenge>,
    /// The final HTTP response's status, when the failure came from one;
    /// absent for network, TLS, disk and other non-HTTP failures.
    #[serde(rename = "httpStatus", default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
}

/// The volume a `disk_full` pause found full.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiskFullView {
    /// The volume's label, else its mount point or drive; absent only when
    /// `dataFolder` is set and its volume could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<String>,
    /// Bytes the download needs beyond what the volume had free; absent
    /// when the size is unknown or the volume had room again, and always
    /// when `dataFolder` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needed_bytes: Option<u64>,
    /// The disk that ran out is the one under Bitwire's own data, not the
    /// download's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub data_folder: bool,
}
