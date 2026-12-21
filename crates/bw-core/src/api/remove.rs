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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub jobs: Vec<JobView>,
    /// Ids of restored jobs whose files stay in the Trash: the system's Trash
    /// gives none back (macOS), a file has the name now, or the Trash no
    /// longer holds it.
    pub in_trash: Vec<String>,
}
