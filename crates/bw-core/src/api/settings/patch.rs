use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{CategorySetting, RemoteChange, UpdateChannel};
use crate::api::capture::{CaptureDialog, SiteRuleView};
use crate::path::ConflictPolicy;
use crate::ports::Preallocate;
use crate::proxy::{ProxyKind, ProxyMode};

/// Every value is checked before any is applied; one invalid value changes
/// nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsPatch {
    #[serde(
        rename = "connections.per_job",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub connections_per_job: Option<u16>,
    #[serde(
        rename = "connections.per_host",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub connections_per_host: Option<u16>,
    #[serde(
        rename = "connections.global",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub connections_global: Option<u16>,
    #[serde(
        rename = "connections.min_segment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub min_segment: Option<String>,
    #[serde(
        rename = "connections.read_timeout",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub read_timeout: Option<String>,
    #[serde(
        rename = "connections.stall_after",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub stall_after: Option<String>,
    #[serde(
        rename = "retry.max_attempts",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub max_attempts: Option<u32>,
    #[serde(rename = "retry.base", default, skip_serializing_if = "Option::is_none")]
    pub retry_base: Option<String>,
    #[serde(rename = "retry.cap", default, skip_serializing_if = "Option::is_none")]
    pub retry_cap: Option<String>,
    #[serde(rename = "retry.max_after", default, skip_serializing_if = "Option::is_none")]
    pub retry_max_after: Option<String>,
    #[serde(
        rename = "resume.on_remote_change",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub on_remote_change: Option<RemoteChange>,
    #[serde(
        rename = "storage.preallocate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub preallocate: Option<Preallocate>,
    #[serde(rename = "storage.conflict", default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictPolicy>,
    #[serde(
        rename = "storage.default_dir",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub default_dir: Option<String>,
    #[serde(
        rename = "storage.sort_by_category",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sort_by_category: Option<bool>,
    /// Every built-in category once, replacing the list in effect.
    #[serde(
        rename = "categories.builtin",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub categories_builtin: Option<Vec<CategorySetting>>,
    /// At most 64 categories, replacing the list in effect.
    #[serde(rename = "categories.user", default, skip_serializing_if = "Option::is_none")]
    pub categories_user: Option<Vec<CategorySetting>>,
    #[serde(
        rename = "checksum.sidecar_discovery",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sidecar_discovery: Option<bool>,
    /// `"forever"`, `"<N>d"` for 1 to 36500 days, or `"<N> items"` for 1 to
    /// 1000000 of the newest finished downloads.
    #[serde(
        rename = "history.retention",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub history_retention: Option<String>,
    #[serde(
        rename = "clipboard.enabled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub clipboard_enabled: Option<bool>,
    #[serde(
        rename = "clipboard.extensions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub clipboard_extensions: Option<Vec<String>>,
    #[serde(rename = "update.check", default, skip_serializing_if = "Option::is_none")]
    pub update_check: Option<bool>,
    #[serde(rename = "update.channel", default, skip_serializing_if = "Option::is_none")]
    pub update_channel: Option<UpdateChannel>,
    #[serde(
        rename = "telemetry.crash_reports",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub crash_reports: Option<bool>,
    /// The whole list, replacing the one in effect.
    #[serde(
        rename = "tls.insecure_hosts",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub insecure_hosts: Option<Vec<String>>,
    #[serde(rename = "proxy.mode", default, skip_serializing_if = "Option::is_none")]
    pub proxy_mode: Option<ProxyMode>,
    #[serde(
        rename = "proxy.manual.type",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub proxy_type: Option<ProxyKind>,
    /// At most 253 bytes, or an IP address; `null` unsets it.
    #[serde(
        rename = "proxy.manual.host",
        default,
        deserialize_with = "crate::api::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub proxy_host: Option<Option<String>>,
    /// 1 to 65535; `null` unsets it.
    #[serde(
        rename = "proxy.manual.port",
        default,
        deserialize_with = "crate::api::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub proxy_port: Option<Option<u16>>,
    #[serde(rename = "proxy.remote_dns", default, skip_serializing_if = "Option::is_none")]
    pub proxy_remote_dns: Option<bool>,
    /// At most 256 bytes; `null` unsets it.
    #[serde(
        rename = "proxy.manual.user",
        default,
        deserialize_with = "crate::api::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub proxy_user: Option<Option<String>>,
    /// At most 256 entries; the whole list, replacing the one in effect.
    #[serde(rename = "proxy.bypass", default, skip_serializing_if = "Option::is_none")]
    pub proxy_bypass: Option<Vec<String>>,
    /// 1KB to 100GB per second, or `null` for unlimited.
    #[serde(
        rename = "limits.download",
        default,
        deserialize_with = "crate::api::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub download_limit: Option<Option<String>>,
    /// At most 8 limits, each 1KB to 100GB per second; the whole list,
    /// replacing the one in effect.
    #[serde(rename = "limits.presets", default, skip_serializing_if = "Option::is_none")]
    pub limit_presets: Option<Vec<String>>,
    /// 1 minute to 24 hours, such as `"10m"`, or `"never"`.
    #[serde(rename = "engine.idle_exit", default, skip_serializing_if = "Option::is_none")]
    pub idle_exit: Option<String>,
    #[serde(
        rename = "plugins.allow_sideload",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub allow_sideload: Option<bool>,
    /// The welcome flow last finished or skipped.
    #[serde(rename = "welcome.version", default, skip_serializing_if = "Option::is_none")]
    pub welcome_version: Option<u32>,
    /// The auto-capture size threshold, such as `"1 MiB"`.
    #[serde(rename = "capture.min_size", default, skip_serializing_if = "Option::is_none")]
    pub capture_min_size: Option<String>,
    /// The whole list of site rules, replacing the one in effect; a site
    /// listed twice keeps its last rule.
    #[serde(
        rename = "capture.site_rules",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub capture_site_rules: Option<Vec<SiteRuleView>>,
    /// When the add dialog shows for a captured download.
    #[serde(rename = "capture.dialog", default, skip_serializing_if = "Option::is_none")]
    pub capture_dialog: Option<CaptureDialog>,
    #[serde(
        rename = "experimental.torrent_dht",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub experimental_torrent_dht: Option<bool>,
}
