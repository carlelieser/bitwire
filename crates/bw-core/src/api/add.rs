//! Wire types of `job.add`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::job::JobView;

/// `job.add`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddParams {
    /// URLs, magnet links, or absolute file paths; one job each.
    pub inputs: Vec<String>,
    #[serde(default)]
    pub options: AddOptions,
    #[serde(default)]
    pub on_duplicate: OnDuplicate,
}

/// What `job.add` does with an input an existing job already has. An input
/// given twice in one call counts once, except with `add`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum OnDuplicate {
    /// Adds nothing and fails with `duplicate` and that job's `jobId`.
    #[default]
    Error,
    /// Adds it again.
    Add,
    /// Leaves it out, and lists the existing job in `skipped`.
    Skip,
    /// Removes the existing job and adds it again. A finished file stays.
    Replace,
}

/// `job.add`'s result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddResult {
    pub jobs: Vec<JobView>,
    /// The existing jobs `onDuplicate: "skip"` left in place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<JobView>,
}

/// Options shared by every input of one `job.add`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddOptions {
    /// Absolute folder for the files; defaults to the queue's, then `storage.default_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// Queue id; defaults to the default queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
}
