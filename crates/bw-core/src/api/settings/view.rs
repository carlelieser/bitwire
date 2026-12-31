use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{CategorySetting, PolicyView, RemoteChange, SettingSources, StartWarning, UpdateChannel};
use crate::api::capture::{CaptureDialog, SiteRuleView};
use crate::path::ConflictPolicy;
use crate::ports::Preallocate;
use crate::proxy::{PasswordRemoved, ProxyKind, ProxyMode};

// The groups carry no doc comment of their own: a flattened group's
// schema is merged into the view's, which keeps the view's description.

/// Every engine setting in effect; also the `settings.changed` payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsView {
    #[serde(flatten)]
    pub connections: ConnectionsSettings,
    #[serde(flatten)]
    pub retry: RetrySettings,
    #[serde(flatten)]
    pub resume: ResumeSettings,
    #[serde(flatten)]
    pub storage: StorageSettings,
    #[serde(flatten)]
    pub categories: CategoriesSettings,
    #[serde(flatten)]
    pub checksum: ChecksumSettings,
    #[serde(flatten)]
    pub history: HistorySettings,
    #[serde(flatten)]
    pub clipboard: ClipboardSettings,
    #[serde(flatten)]
    pub update: UpdateSettings,
    #[serde(flatten)]
    pub telemetry: TelemetrySettings,
    #[serde(flatten)]
    pub tls: TlsSettings,
    #[serde(flatten)]
    pub proxy: ProxySettings,
    #[serde(flatten)]
    pub limits: LimitsSettings,
    #[serde(flatten)]
    pub engine: EngineSettings,
    #[serde(flatten)]
    pub plugins: PluginsSettings,
    #[serde(flatten)]
    pub welcome: WelcomeSettings,
    #[serde(flatten)]
    pub capture: CaptureSettings,
    #[serde(flatten)]
    pub experimental: ExperimentalSettings,
    /// The layer each setting above comes from, by its key.
    pub sources: SettingSources,
    /// The managed policy, when the machine has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<PolicyView>,
    /// What the engine's start left out, each once; absent when nothing.
    #[serde(rename = "startWarnings", default, skip_serializing_if = "Vec::is_empty")]
    pub start_warnings: Vec<StartWarning>,
    /// Whether no download folder is set because the system's own is a
    /// folder whose name is not valid Unicode; `storage.default_dir` is
    /// then empty, and an add with no folder is refused (#598). Absent
    /// when false.
    #[serde(
        rename = "defaultDirUnusable",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub default_dir_unusable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectionsSettings {
    #[serde(rename = "connections.per_job")]
    pub per_job: u16,
    #[serde(rename = "connections.per_host")]
    pub per_host: u16,
    #[serde(rename = "connections.global")]
    pub global: u16,
    #[serde(rename = "connections.min_segment")]
    pub min_segment: String,
    #[serde(rename = "connections.read_timeout")]
    pub read_timeout: String,
    #[serde(rename = "connections.stall_after")]
    pub stall_after: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RetrySettings {
    #[serde(rename = "retry.max_attempts")]
    pub max_attempts: u32,
    #[serde(rename = "retry.base")]
    pub base: String,
    #[serde(rename = "retry.cap")]
    pub cap: String,
    #[serde(rename = "retry.max_after")]
    pub max_after: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResumeSettings {
    #[serde(rename = "resume.on_remote_change")]
    pub on_remote_change: RemoteChange,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StorageSettings {
    #[serde(rename = "storage.preallocate")]
    pub preallocate: Preallocate,
    /// What a job does when a file already has its name.
    #[serde(rename = "storage.conflict")]
    pub conflict: ConflictPolicy,
    #[serde(rename = "storage.default_dir")]
    pub default_dir: String,
    /// Whether a job with no folder of its own or its queue's goes to its
    /// category's folder.
    #[serde(rename = "storage.sort_by_category")]
    pub sort_by_category: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CategoriesSettings {
    /// The built-in categories, each once, in the order they are matched.
    #[serde(rename = "categories.builtin")]
    pub builtin: Vec<CategorySetting>,
    /// The person's categories, matched before the built-in ones.
    #[serde(rename = "categories.user")]
    pub user: Vec<CategorySetting>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChecksumSettings {
    /// Whether `job.probe` looks for a checksum file published next to the URL.
    #[serde(rename = "checksum.sidecar_discovery")]
    pub sidecar_discovery: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HistorySettings {
    /// How long finished downloads stay in the history: `"forever"`,
    /// `"30d"`, or `"500 items"`.
    #[serde(rename = "history.retention")]
    pub retention: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClipboardSettings {
    /// Whether the desktop app watches the clipboard for links to offer.
    #[serde(rename = "clipboard.enabled")]
    pub enabled: bool,
    /// The file extensions the clipboard monitor offers, lowercase and without a dot.
    #[serde(rename = "clipboard.extensions")]
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateSettings {
    /// Whether the desktop app looks for updates by itself.
    #[serde(rename = "update.check")]
    pub check: bool,
    #[serde(rename = "update.channel")]
    pub channel: UpdateChannel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TelemetrySettings {
    /// Whether a crash writes a report on this machine, kept there and
    /// sent nowhere (FEATURES F-7.3).
    #[serde(rename = "telemetry.crash_reports")]
    pub crash_reports: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TlsSettings {
    /// Hosts whose certificates are not checked: exact host names or IP
    /// addresses in canonical form, sorted.
    #[serde(rename = "tls.insecure_hosts")]
    pub insecure_hosts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProxySettings {
    /// Where connections take their proxy from.
    #[serde(rename = "proxy.mode")]
    pub mode: ProxyMode,
    #[serde(rename = "proxy.manual.type")]
    pub kind: ProxyKind,
    /// The manual proxy's host name or IP address; absent until set.
    #[serde(
        rename = "proxy.manual.host",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub host: Option<String>,
    /// The manual proxy's port; absent until set.
    #[serde(
        rename = "proxy.manual.port",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub port: Option<u16>,
    /// Whether a SOCKS5 proxy looks up the names of targets.
    #[serde(rename = "proxy.remote_dns")]
    pub remote_dns: bool,
    /// The user name the manual proxy signs in with; absent until set.
    #[serde(
        rename = "proxy.manual.user",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub user: Option<String>,
    /// Whether the credential store holds the manual proxy's password, set
    /// by `proxy.setPassword`; read only, and never in `settings.patch`.
    #[serde(rename = "proxy.manual.passwordSaved")]
    pub password_saved: bool,
    /// Why the engine deleted the last saved password, until a new one is
    /// saved or `proxy.manual.user` is emptied; read only, and absent while
    /// there is no such fact.
    #[serde(
        rename = "proxy.passwordRemoved",
        skip_serializing_if = "Option::is_none",
        default
    )]
    pub password_removed: Option<PasswordRemoved>,
    /// What goes direct, in canonical form and in order: hosts, `*.domain`
    /// or `.domain`, addresses, and CIDR ranges.
    #[serde(rename = "proxy.bypass")]
    pub bypass: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LimitsSettings {
    /// The engine's download limit per second, such as `"5MB"`; absent is
    /// unlimited.
    #[serde(rename = "limits.download", default, skip_serializing_if = "Option::is_none")]
    pub download: Option<String>,
    /// The limits per second the tray and status bar offer, slowest first.
    #[serde(rename = "limits.presets", default)]
    pub presets: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EngineSettings {
    /// How long the engine runs with no client and no work before it
    /// exits, such as `"10m"`, or `"never"`.
    #[serde(rename = "engine.idle_exit")]
    pub idle_exit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PluginsSettings {
    /// Whether a plugin may be installed from a file.
    #[serde(rename = "plugins.allow_sideload")]
    pub allow_sideload: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WelcomeSettings {
    /// The welcome flow last finished or skipped; 0 until one is.
    #[serde(rename = "welcome.version")]
    pub version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExperimentalSettings {
    /// Whether torrent DHT peer discovery is enabled. Experimental: the
    /// value is stored and listed, and the engine's torrent sessions do
    /// not consult it yet.
    #[serde(rename = "experimental.torrent_dht")]
    pub torrent_dht: bool,
}

/// The browser extension's settings (FEATURES F-1.4): the auto-capture
/// threshold, the per-site rules, and when the add dialog shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CaptureSettings {
    /// Captured downloads larger than this are taken over; shown as
    /// `settings.get` shows every size.
    #[serde(rename = "capture.min_size")]
    pub min_size: String,
    #[serde(rename = "capture.site_rules")]
    pub site_rules: Vec<SiteRuleView>,
    /// When the add dialog shows for a captured download.
    #[serde(rename = "capture.dialog")]
    pub dialog: CaptureDialog,
}
