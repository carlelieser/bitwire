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

/// The room on the folder's volume; `freeBytes` is `null`, with no volume,
/// when `reason` says why it was not measured.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FreeSpaceResult {
    /// The volume's label, else its mount point or drive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<String>,
    /// Always sent: `null` when the folder was not measured.
    #[schemars(required, extend("type" = ["integer", "null"]))]
    pub free_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Unmeasured>,
}

/// Why `fs.freeSpace` did not measure a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Unmeasured {
    /// The folder is on another machine, which opening would send the
    /// person's sign-in to (#511).
    NetworkPath,
}

impl FreeSpaceResult {
    pub fn measured(volume: String, free_bytes: u64) -> Self {
        Self {
            volume: Some(volume),
            free_bytes: Some(free_bytes),
            reason: None,
        }
    }

    pub fn unmeasured(reason: Unmeasured) -> Self {
        Self {
            volume: None,
            free_bytes: None,
            reason: Some(reason),
        }
    }
}
