//! A job category sorting could not move (ARCHITECTURE §9.2): its folder
//! stayed because its category's would pass a folder's bound.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Why category sorting left a job in the folder it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum FolderKeptReason {
    /// The category's folder would be longer than a job's may be.
    TooLong,
}

/// The job stayed in its folder: `category`'s folder, which is not kept,
/// was the one too long.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FolderKept {
    pub reason: FolderKeptReason,
    /// The id of the category whose folder it was.
    pub category: String,
}

impl FolderKept {
    /// Kept because `category`'s folder is too long.
    pub fn too_long(category: &str) -> Self {
        Self {
            reason: FolderKeptReason::TooLong,
            category: category.to_owned(),
        }
    }
}
