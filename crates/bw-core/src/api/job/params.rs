//! Parameters and results of the `job.*` methods other than `job.add`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::JobView;
use crate::api::commands::Edge;
use crate::api::select::Selection;
use crate::ports::Probe;

/// The most jobs one `job.list` page holds.
pub const MAX_PAGE: u32 = 1_000;
pub const DEFAULT_PAGE: u32 = 100;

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
