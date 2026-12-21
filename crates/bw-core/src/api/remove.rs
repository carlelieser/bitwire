//! `job.remove` and `job.forget`: taking jobs off the list.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
}
