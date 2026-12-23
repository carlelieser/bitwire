//! Jobs as clients see them, and the parameters and results of the
//! `job.*` methods.

mod checksum;
mod log;
mod params;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use self::checksum::{ChecksumOriginView, ChecksumStatus, ChecksumView};
pub use self::log::{JobLogView, LogEntryView};
pub use self::params::{
    DEFAULT_PAGE, JobsResult, ListFields, ListParams, ListResult, ListSort, MAX_IDS, MAX_PAGE, MoveParams,
    ProbeParams, ProbeResult, PublishedChecksum, SortDirection, SortField,
};
use super::commands::{ConnectionView, SegmentsView};
use super::request::RequestView;
use crate::checksum::Algorithm;
use crate::job::{Failure, State};
pub use crate::job::{JobState, PauseReason as PausedReason};
use crate::path::ConflictPolicy;
use crate::ports::{AuthChallenge, DiskFull, FailureDetail, JobRecord};
use crate::text_bounds::{JobText, cut};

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
    /// The folder its files go to, fixed when the job was added; one
    /// category sorting chose follows the category until the file is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// The id of its category (FEATURES F-3.3).
    pub category: String,
    /// The person set the category; otherwise the job's name and media
    /// type give it.
    pub is_category_chosen: bool,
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
    /// The texts shown cut to their bound (ARCHITECTURE §9.2): of a job
    /// stored before the bounds, or what a server or the engine wrote.
    /// Absent when none was cut.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub truncated: Vec<JobText>,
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

/// The texts of one view, each within its bound, and which were cut.
#[derive(Default)]
struct Shown {
    truncated: Vec<JobText>,
}

impl Shown {
    fn text(&mut self, text: JobText, value: &str) -> String {
        let (kept, is_cut) = cut(text, value);
        if is_cut {
            self.truncated.push(text);
        }
        kept.to_owned()
    }
}

/// The parts of a view that hold text a job stored or was told.
struct Texts {
    input: String,
    directory: Option<String>,
    mime: Option<String>,
    disk_full: Option<DiskFullView>,
    paused_reason: Option<PausedReason>,
    error: Option<JobErrorView>,
}

impl Texts {
    fn of(job: &JobRecord, shown: &mut Shown) -> Self {
        let (paused_reason, error) = reason(job, shown);
        Self {
            input: shown.text(JobText::Input, &job.input.to_string()),
            directory: job
                .directory
                .as_ref()
                .map(|folder| shown.text(JobText::Directory, &folder.display().to_string())),
            mime: job.mime.as_deref().map(|mime| shown.text(JobText::Mime, mime)),
            disk_full: job.disk_full.as_ref().map(|full| DiskFullView::new(full, shown)),
            paused_reason,
            error,
        }
    }
}

/// Why a paused job waits, or what a failed one failed with.
fn reason(job: &JobRecord, shown: &mut Shown) -> (Option<PausedReason>, Option<JobErrorView>) {
    match job.state {
        State::Paused { reason, .. } => (Some(reason), None),
        State::Failed(Failure { kind, .. }) => (
            None,
            Some(JobErrorView {
                kind: kind.name().to_owned(),
                message: job
                    .error_message
                    .as_deref()
                    .map(|message| shown.text(JobText::ErrorMessage, message)),
                detail: job.error_detail,
                challenge: job.error_challenge.clone(),
            }),
        ),
        _ => (None, None),
    }
}

impl DiskFullView {
    fn new(full: &DiskFull, shown: &mut Shown) -> Self {
        Self {
            volume: shown.text(JobText::DiskFullVolume, &full.volume),
            needed_bytes: full.needed_bytes,
        }
    }
}

/// The job's checksums as clients see them; one whose algorithm
/// `is_supported` refuses shows as unsupported.
fn checksum_views(job: &JobRecord, is_supported: impl Fn(&Algorithm) -> bool) -> Vec<ChecksumView> {
    job.checksums
        .iter()
        .map(|checksum| ChecksumView::new(checksum, &is_supported, job.ignores_content_digest))
        .collect()
}

impl JobView {
    /// The view of `job`; a checksum whose algorithm `is_supported` refuses
    /// shows as unsupported.
    pub fn new(job: &JobRecord, is_supported: impl Fn(&Algorithm) -> bool) -> Self {
        let mut shown = Shown::default();
        let texts = Texts::of(job, &mut shown);
        Self {
            id: job.id.to_string(),
            queue: job.queue.to_string(),
            name: job.name.clone(),
            input: texts.input,
            state: job.state.into(),
            paused_reason: texts.paused_reason,
            disk_full: texts.disk_full,
            error: texts.error,
            directory: texts.directory,
            category: job.category.clone(),
            is_category_chosen: job.is_category_chosen,
            total_bytes: job.total_bytes,
            completed_bytes: job.completed_bytes,
            mime: texts.mime,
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
            checksums: checksum_views(job, is_supported),
            max_connections: job.max_connections,
            download_limit: job.download_limit,
            conflict: job.conflict.policy,
            file_replaced: job.is_file_replaced,
            segments: None,
            connections: None,
            request: None,
            target_connections: None,
            host_connection_limit: None,
            log: None,
            truncated: shown.truncated,
        }
    }
}
