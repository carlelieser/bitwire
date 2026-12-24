//! `job.remove` and `job.forget`: taking jobs off the list, and
//! `job.restore`: Undo for `job.remove` (FEATURES §5.1).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::RpcError;
use super::job::JobView;
use super::select::{Selection, Skips};
use crate::ports::StorageErrorKind;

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
    /// The state group the person confirmed every job in. A job in the
    /// other group by the time it is removed stays, skipped as
    /// `state_changed`, so `deleteData` never trashes a file nobody was
    /// asked about. Without it, each job is removed as it is then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<StateGroup>,
    /// `undo` from an earlier `job.remove` whose window is still open: the
    /// jobs this call removes join it, so one Undo brings back what a
    /// client removed in several calls, and its 60 s window starts again
    /// when this call ends. One whose window closed is `not_found`, and nothing
    /// changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StateGroup {
    /// Complete.
    Finished,
    /// In any other state.
    Unfinished,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemoveResult {
    /// How many jobs were removed.
    #[serde(default)]
    pub removed_count: u64,
    /// The ids of the first 100,000 removed jobs, in order; every one
    /// while `removedCount` is no more.
    #[serde(default)]
    pub ids: Vec<String>,
    /// How many of their files went to the Trash.
    #[serde(default)]
    pub trashed_count: u64,
    #[serde(flatten)]
    pub skips: Skips,
    /// Removed jobs whose file would not go to the Trash, or whose part
    /// would not be deleted: the data stays where it was, and `undo`
    /// brings the job back. The first 1,000.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_kept: Vec<KeptData>,
    /// How many removed jobs kept their data so.
    #[serde(default)]
    pub data_kept_count: u64,
    /// For `job.restore`, which can bring the removed jobs back for 60 s
    /// and until the engine stops. Absent when none can come back: jobs
    /// whose unfinished data was deleted, and every forgotten job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
}

/// A removed job whose data the disk would not let go.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeptData {
    pub id: String,
    /// Why the disk refused.
    pub storage: StorageErrorKind,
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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
    /// How many jobs did not come back because a batch failed (`error`
    /// says why); the same `undo` brings them back while its window is
    /// open, and they keep their names until then.
    #[serde(default)]
    pub remaining_count: u64,
    /// Why the batch that did not come back failed, as a refused call
    /// says it; absent when every job came back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}
