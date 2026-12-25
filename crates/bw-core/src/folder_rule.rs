use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The rule a refused folder broke, told apart by its `name`. A folder
/// that is too long is `data.size`, not a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", rename_all = "camelCase")]
pub enum FolderRule {
    /// The path is not a full one, by the rules of the system the engine
    /// runs on: `/x` is not on Windows, and `C:\x` is not anywhere else.
    NotAbsolute,
    /// Nothing is at the path.
    NotFound,
    /// A file, not a folder, is at the path.
    NotADirectory,
    /// The engine cannot create a file in the folder.
    NotWritable,
}
