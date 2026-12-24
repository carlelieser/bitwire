//! `job.remove` and `job.forget`: taking jobs off the list, and
//! `job.restore`: Undo for `job.remove` (FEATURES §5.1).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::job::JobView;
use super::select::Selection;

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
    /// For `job.restore`, which can bring the removed jobs back for 60 s
    /// and until the engine stops. Absent when none can come back: jobs
    /// whose unfinished data was deleted, and every forgotten job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
}

/// `job.restore`: brings back the jobs one `job.remove` took off the list,
/// in their places, and their files from the Trash where the system allows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RestoreParams {
    /// `undo` from the `job.remove` result.
    pub undo: String,
}

/// What `job.restore` answers. Its size does not grow with the jobs past
/// what it lists ([`listing`](crate::api::listing)).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    /// The first restored jobs, in the order they were removed: at most 1,000,
    /// and fewer when their views would pass 4 MiB.
    pub jobs: Vec<JobView>,
    /// How many jobs came back.
    #[serde(default)]
    pub restored_count: u64,
    /// The ids of the first 100,000 restored jobs, in the same order; every
    /// one while `restoredCount` is no more.
    #[serde(default)]
    pub ids: Vec<String>,
    /// Ids of the first 100,000 restored jobs whose files did not come
    /// back: a file has the name now, so the file stays in the Trash, or
    /// the Trash no longer holds it.
    pub files_not_restored: Vec<String>,
    /// How many restored jobs' files did not come back.
    #[serde(default)]
    pub files_not_restored_count: u64,
}
