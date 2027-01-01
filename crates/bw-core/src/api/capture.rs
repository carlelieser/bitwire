//! The `capture.*` methods (ARCHITECTURE §9.2): what the browser extension's
//! connection reads and writes over the capture token.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::job::JobState;
use crate::ports::JobRecord;

/// How many jobs `capture.listRecent` lists by default, and the most it lists.
pub const DEFAULT_RECENT: u32 = 5;
pub const MAX_RECENT: u32 = 50;

/// A browser whose extension has connected to this engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrowserConnectionView {
    /// One of the engine's browser names, `other` for one it does not name.
    pub browser: String,
    /// Unix seconds of the last connection.
    pub last_at: i64,
    pub extension_id: String,
}

/// `capture.connect`'s params: the browser and extension id the native host
/// read from the caller it was started with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectParams {
    pub browser: String,
    pub extension_id: String,
}

/// `capture.listConnected`'s result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListConnectedResult {
    /// Every stored connection whose browser is one of the engine's names and
    /// whose extension id is one; an entry the engine's own writes would not
    /// have made is left out.
    pub connected: Vec<BrowserConnectionView>,
}

/// `capture.listRecent`'s params.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListRecentParams {
    /// How many jobs to list; [`DEFAULT_RECENT`] when absent, at most
    /// [`MAX_RECENT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// A captured job as `capture.listRecent` shows it: its name, progress, and
/// state, and nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecentJob {
    /// ULID.
    pub id: String,
    pub name: String,
    pub state: JobState,
    pub completed_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
}

/// `capture.listRecent`'s result, newest capture first; a job since removed
/// is left out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListRecentResult {
    pub jobs: Vec<RecentJob>,
}

impl RecentJob {
    pub fn of(job: &JobRecord) -> Self {
        Self {
            id: job.id.to_string(),
            name: job.source.name.clone(),
            state: JobState::from(job.status.state),
            completed_bytes: job.content.completed_bytes,
            total_bytes: job.content.total_bytes,
        }
    }
}

/// Whether a site always captures or never.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SiteRule {
    Always,
    Never,
}

/// One site's capture rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SiteRuleView {
    pub site: String,
    pub rule: SiteRule,
}

/// `capture.setSiteRule`'s rule: `default` leaves the site to the global
/// default, removing any rule it had.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SiteRuleChoice {
    Always,
    Never,
    Default,
}

/// `capture.setSiteRule`'s params.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetSiteRuleParams {
    pub site: String,
    pub rule: SiteRuleChoice,
}

/// When the add dialog shows for a captured download (FEATURES F-1.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaptureDialog {
    Always,
    /// Size unknown, sign-in required, or a name clash.
    #[default]
    WhenNeeded,
    Never,
}

/// `capture.getSettings`'s result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSettings {
    /// The auto-capture size threshold, as `settings.get` shows it.
    pub min_size: String,
    pub site_rules: Vec<SiteRuleView>,
    pub dialog: CaptureDialog,
}
