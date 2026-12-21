//! Parameters and result of `fs.freeSpace`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `fs.freeSpace`: the room where a download added with these options would
/// land. Absent fields resolve as `job.add` does: the queue's folder, else
/// `storage.default_dir`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FreeSpaceParams {
    /// Absolute folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// ULID; absent means the default queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FreeSpaceResult {
    /// The volume's label, else its mount point or drive.
    pub volume: String,
    pub free_bytes: u64,
}
