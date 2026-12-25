//! Wire types of `job.checkDuplicates`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::job::JobState;

/// The most rows one `job.checkDuplicates` takes, as `job.previewNames`
/// takes (ARCHITECTURE §9.2).
pub const MAX_DUPLICATE_ROWS: usize = 500;

/// `job.checkDuplicates`: which inputs an add that skips, replaces, or
/// refuses duplicates would treat as one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckDuplicatesParams {
    /// The rows of one add, in order, each a URL, magnet link, or absolute
    /// file path as `job.add` takes it. At most [`MAX_DUPLICATE_ROWS`].
    pub inputs: Vec<String>,
}

/// `job.checkDuplicates`'s result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckDuplicatesResult {
    /// One answer for each of `inputs`, in order.
    pub duplicates: Vec<DuplicateRow>,
}

/// What `job.add` with `onDuplicate` `skip`, `replace`, or `error` makes of
/// one row. With `add` a row a job has is added, and a repeat is still left out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum DuplicateRow {
    /// No job has the input, and no row before it does.
    Fresh,
    /// A job has the input, compared without the login either holds: the
    /// first of them by place in the list.
    Existing { job: String, state: JobState },
    /// The row at `of`, before this one, has the same input, and the add
    /// keeps that row alone.
    Repeat { of: u32 },
}
