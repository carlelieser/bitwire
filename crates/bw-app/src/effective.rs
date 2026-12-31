use std::path::PathBuf;
use std::time::Duration;

use bw_core::api::capture::{CaptureDialog, SiteRuleView};
use bw_core::api::settings::{RemoteChange, UpdateChannel};
use bw_core::category::Categories;
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::path::ConflictPolicy;
use bw_core::ports::Preallocate;
use bw_core::proxy::{Bypass, ManualProxy, ProxyKind, ProxyMode, ProxySettings, ProxyUse};
use bw_core::request::RequestOptions;
use bw_core::retention::Retention;
use url::Host;

use crate::{BATCH, Pace, Tuning};

const DEFAULT_CLIPBOARD_EXTENSIONS: [&str; 7] = ["iso", "zip", "dmg", "exe", "msi", "7z", "rar"];

const DEFAULT_LIMIT_PRESETS: [u64; 3] = [1_000_000, 5_000_000, 10_000_000];

#[derive(Clone, Debug)]
pub struct Settings {
    /// `storage.default_dir`; must be absolute.
    pub default_dir: PathBuf,
    /// `storage.sort_by_category`: a job with no folder of its own or its
    /// queue's goes to its category's.
    pub sort_by_category: bool,
    pub categories: Categories,
    pub max_attempts: u32,
    pub retry_base: Duration,
    pub retry_cap: Duration,
    /// `retry.max_after`: the longest a `Retry-After` is honored.
    pub retry_max_after: Duration,
    pub checkpoint_interval: Duration,
    pub undo_window: Duration,
    pub batch_size: usize,
    pub connections_per_job: usize,
    /// Read once, as the engine starts.
    pub connections_per_host: usize,
    pub connections_global: usize,
    pub min_segment: u64,
    /// `connections.read_timeout`: how long a server may send nothing,
    /// while a response or the next body bytes are due, before the request
    /// fails and is retried.
    pub read_timeout: Duration,
    /// `connections.stall_after`: how long a connection may receive nothing
    /// before it shows as stalled; shorter than the read timeout.
    pub stall_after: Duration,
    pub on_remote_change: RemoteChange,
    pub preallocate: Preallocate,
    pub conflict: ConflictPolicy,
    pub sidecar_discovery: bool,
    pub history_retention: Retention,
    pub retention_pace: Pace,
    /// `clipboard.enabled` and `clipboard.extensions`: kept here for the
    /// desktop app, which watches the clipboard.
    pub clipboard_enabled: bool,
    pub clipboard_extensions: Vec<String>,
    /// `update.check` and `update.channel`: kept here for the desktop app,
    /// which does the updating.
    pub update_check: bool,
    pub update_channel: UpdateChannel,
    /// `telemetry.crash_reports`: kept here for the processes whose panic
    /// hooks write crash reports while it is on.
    pub crash_reports: bool,
    pub insecure_hosts: InsecureHosts,
    /// `proxy.*`: the proxy each new connection goes through, running
    /// transfers' included.
    pub proxy: ProxyKeys,
    /// `limits.download`: the engine's download limit in bytes per second;
    /// `None` is unlimited. Applies to running transfers at once.
    pub download_limit: Option<u64>,
    /// `limits.presets`: the limits the tray and status bar offer, in bytes
    /// per second, slowest first.
    pub limit_presets: Vec<u64>,
    /// `engine.idle_exit`: how long the engine runs with no client and no
    /// work before it exits; `None` is never.
    pub idle_exit: Option<Duration>,
    pub allow_sideload: bool,
    /// Kept here for the desktop app, which shows the welcome flow.
    pub welcome_version: u32,
    /// `capture.min_size`: captured downloads larger than this are taken
    /// over by Bitwire.
    pub capture_min_size: u64,
    /// `capture.site_rules`: per-site capture rules, shared by every browser.
    pub capture_site_rules: Vec<SiteRuleView>,
    /// `capture.dialog`: when the add dialog shows for a captured download.
    pub capture_dialog: CaptureDialog,
    /// `experimental.torrent_dht`: stored and listed; not consulted yet.
    pub experimental_torrent_dht: bool,
    pub tuning: Tuning,
}

impl Settings {
    pub fn new(default_dir: PathBuf) -> Self {
        Self {
            default_dir,
            sort_by_category: false,
            categories: Categories::default(),
            max_attempts: 10,
            retry_base: Duration::from_secs(1),
            retry_cap: Duration::from_secs(300),
            retry_max_after: Duration::from_secs(3_600),
            checkpoint_interval: Duration::from_secs(1),
            undo_window: Duration::from_secs(60),
            batch_size: BATCH,
            connections_per_job: 8,
            connections_per_host: 16,
            connections_global: 64,
            min_segment: 1024 * 1024,
            read_timeout: Duration::from_secs(30),
            stall_after: Duration::from_secs(10),
            on_remote_change: RemoteChange::Restart,
            preallocate: Preallocate::Auto,
            conflict: ConflictPolicy::Rename,
            sidecar_discovery: false,
            history_retention: Retention::Forever,
            retention_pace: Pace::default(),
            clipboard_enabled: false,
            clipboard_extensions: DEFAULT_CLIPBOARD_EXTENSIONS.map(str::to_owned).to_vec(),
            update_check: true,
            update_channel: UpdateChannel::Stable,
            crash_reports: false,
            insecure_hosts: InsecureHosts::default(),
            proxy: ProxyKeys::default(),
            download_limit: None,
            limit_presets: DEFAULT_LIMIT_PRESETS.to_vec(),
            idle_exit: Some(Duration::from_secs(600)),
            allow_sideload: true,
            welcome_version: 0,
            capture_min_size: 1024 * 1024,
            capture_site_rules: Vec::new(),
            capture_dialog: CaptureDialog::WhenNeeded,
            experimental_torrent_dht: false,
            tuning: Tuning::default(),
        }
    }

    /// How an attempt's requests are made, fixed as the attempt starts.
    pub(crate) fn request_options(&self) -> RequestOptions {
        RequestOptions {
            read_timeout: Some(self.read_timeout),
            insecure_hosts: self.insecure_hosts.clone(),
            proxy: self.proxy.settings(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProxyKeys {
    pub mode: ProxyMode,
    pub kind: ProxyKind,
    pub host: Option<Host<String>>,
    pub port: Option<u16>,
    pub remote_dns: bool,
    /// Unused until the proxy's sign-in exists.
    pub user: Option<String>,
    pub bypass: Bypass,
}

impl Default for ProxyKeys {
    fn default() -> Self {
        Self {
            mode: ProxyMode::System,
            kind: ProxyKind::Http,
            host: None,
            port: None,
            remote_dns: true,
            user: None,
            bypass: Bypass::default(),
        }
    }
}

impl ProxyKeys {
    /// Manual mode without a host or port, which a layer no write changes
    /// can set, fails closed: no connection the proxy would carry is made.
    pub(crate) fn settings(&self) -> ProxySettings {
        let using = match (self.mode, &self.host, self.port) {
            (ProxyMode::System, ..) => ProxyUse::System,
            (ProxyMode::None, ..) => ProxyUse::None,
            (ProxyMode::Manual, Some(host), Some(port)) => ProxyUse::Manual(ManualProxy {
                kind: self.kind,
                host: host.clone(),
                port,
                remote_dns: self.remote_dns,
            }),
            (ProxyMode::Manual, ..) => ProxyUse::Unusable,
        };
        ProxySettings {
            using,
            bypass: self.bypass.clone(),
        }
    }
}
