//! Wire types of `job.previewNames`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::RpcError;
use crate::category::FolderKept;
use crate::path::ConflictPolicy;

/// The most rows one `job.previewNames` takes, so one question cannot hold
/// the volume for long (ARCHITECTURE §9.2).
pub const MAX_PREVIEW_ROWS: usize = 500;

/// `job.previewNames`: what `job.add` would do to each row's name now. The
/// answer is advice: nothing is reserved or changed, and the add decides
/// again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PreviewNamesParams {
    /// The rows of one add, in order: a row's name is numbered around the
    /// names of the rows before it. At most [`MAX_PREVIEW_ROWS`].
    pub inputs: Vec<PreviewInput>,
    #[serde(default)]
    pub options: PreviewOptions,
}

/// One row of the add, with what decides its name and its folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewInput {
    /// The row's URL, magnet link, or absolute file path.
    pub input: String,
    /// The name the person typed, as `job.add` takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The name `job.probe` found, taken while the row has no `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_name: Option<String>,
    /// The media type `job.probe` found, which category sorting places a
    /// file by once its name has no extension the categories know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// The row's own category id, in place of the shared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// The row's own policy, in place of the shared one; `overwrite` needs
    /// `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictPolicy>,
    /// The row's add key, as `job.add` takes it, so a row sends the same
    /// fields to both. Never read here, and never refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// What every row takes unless it has its own, as `job.add`'s options.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

/// `job.previewNames`'s result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewNamesResult {
    /// One answer for each of `inputs`, in order.
    pub names: Vec<RowPreview>,
}

/// What an add would do to one row. The call refuses no row: a row the
/// add would refuse carries the refusal in `error` (P-40).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RowPreview {
    #[serde(flatten)]
    pub name: NamePreview,
    /// Category sorting would put the row's file in a folder past a job's
    /// bound, so the add keeps the folder it has without its category's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_kept: Option<FolderKept>,
    /// The refusal `job.add` would give the row, with `name` `refused`:
    /// today a file path, its folder and name together, past a job's
    /// folder bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl From<NamePreview> for RowPreview {
    fn from(name: NamePreview) -> Self {
        Self {
            name,
            folder_kept: None,
            error: None,
        }
    }
}

/// What an add would do to one row's name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum NamePreview {
    /// The file is saved as `name`, which is a numbered name (`name (1).ext`)
    /// when `numbered`: a file or another job's name, or a row before this
    /// one, has the name asked for.
    SaveAs { name: String, numbered: bool },
    /// Policy `overwrite`: a file has `name`, and goes to the Trash when the
    /// download is complete.
    Replace { name: String },
    /// Policy `skip`: the add leaves the row out (`notAdded`), as a file has
    /// the name the row chose.
    LeftOut,
    /// A file has the name the row will take after its probe, so the job
    /// is added and fails with `file_exists` before it fetches anything,
    /// under `policy`: `skip` or `fail`.
    WillFail { policy: ConflictPolicy },
    /// Policy `overwrite`: a folder has the name, which no policy replaces,
    /// so the job fails with `file_exists` and detail `folder_in_the_way`
    /// when its download is complete.
    FolderInTheWay,
    /// The row has neither `name` nor `suggestedName`: the server names it.
    Unnamed,
    /// `name` is not a file name `job.add` accepts.
    InvalidName,
    /// `job.add` would refuse the row; the row's `error` says why.
    Refused,
}
