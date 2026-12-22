//! Parameters and result of `history.countExpired`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `history.countExpired`: a `history.retention` value to count for, as
/// `settings.patch` takes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CountExpiredParams {
    pub retention: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CountExpiredResult {
    /// The finished downloads the value would remove from the history now.
    pub count: u64,
}
