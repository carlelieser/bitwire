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
    /// While the engine watches a wall clock reading it does not believe
    /// yet (FEATURES F-3.4): what the value would remove once it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingExpiry>,
}

/// What a `history.retention` value would remove by the wall clock reading
/// the engine watches, which it believes once it has watched it long
/// enough.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PendingExpiry {
    /// The finished downloads the value would remove in all were the wall
    /// clock's current reading the time, those of `count` among them. It
    /// is an estimate of what goes when the watch ends: the engine then
    /// believes the reading it first watched plus the running time watched,
    /// which is this reading plus the running time still to watch less
    /// the time the engine was off since it first watched, so more or
    /// fewer may go.
    pub count: u64,
    /// The engine's running time still to watch the reading for, in
    /// whole seconds rounded up; the time the engine is not running does
    /// not count.
    pub remaining_seconds: u64,
}
