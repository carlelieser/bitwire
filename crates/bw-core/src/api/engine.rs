//! `engine.status` and `engine.setLimits`.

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

/// `engine.setLimits`: absent fields stay as they are. The engine's limits
/// are the setting `limits.download`; a queue's is set with `queue.update`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetLimitsParams {
    /// 1,000 to 100,000,000,000 bytes per second, or `null` for unlimited.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub download: Option<Option<u64>>,
}

/// The engine's limits in effect: what `engine.setLimits` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineLimits {
    /// Bytes per second; absent is unlimited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download: Option<u64>,
}
