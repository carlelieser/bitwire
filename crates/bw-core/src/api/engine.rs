//! The result of the `engine.status` method.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `engine.status`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub version: String,
    /// Jobs holding a queue slot: starting, active, waiting, and finishing.
    pub running_jobs: u32,
    pub queued_jobs: u32,
    pub paused_jobs: u32,
    /// A job was ever added, even if none is left: tells a first run from
    /// a cleared history.
    pub has_had_jobs: bool,
}
