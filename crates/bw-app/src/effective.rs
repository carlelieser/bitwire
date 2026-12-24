//! The settings in effect, as the use cases read them (ARCHITECTURE §12.4).

use std::path::PathBuf;
use std::time::Duration;

use bw_core::api::settings::{RemoteChange, UpdateChannel};
use bw_core::category::Categories;
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::path::ConflictPolicy;
use bw_core::ports::Preallocate;
use bw_core::proxy::{Bypass, ManualProxy, ProxyKind, ProxyMode, ProxySettings, ProxyUse};
use bw_core::request::RequestOptions;
use bw_core::retention::Retention;
use url::Host;

use crate::{BATCH, Pace};

/// What the clipboard monitor offers until `clipboard.extensions` says otherwise.
const DEFAULT_CLIPBOARD_EXTENSIONS: [&str; 7] = ["iso", "zip", "dmg", "exe", "msi", "7z", "rar"];

/// `limits.presets` until set: 1, 5, and 10 MB/s.
const DEFAULT_LIMIT_PRESETS: [u64; 3] = [1_000_000, 5_000_000, 10_000_000];

/// Effective configuration the use cases read (ARCHITECTURE §12.4).
#[derive(Clone, Debug)]
pub struct Settings {
    /// `storage.default_dir`; must be absolute.
    pub default_dir: PathBuf,
    /// `storage.sort_by_category`: a job with no folder of its own or its
    /// queue's goes to its category's.
    pub sort_by_category: bool,
    /// `categories.builtin` and `categories.user`.
    pub categories: Categories,
    /// `retry.max_attempts`.
    pub max_attempts: u32,
    /// `retry.base` and `retry.cap`.
    pub retry_base: Duration,
    pub retry_cap: Duration,
    /// `retry.max_after`: the longest a `Retry-After` is honored.
    pub retry_max_after: Duration,
    /// How often progress is checkpointed and published.
    pub checkpoint_interval: Duration,
    /// How long `job.restore` can bring back what a `job.remove` took.
    pub undo_window: Duration,
    /// How many jobs a bulk command decides and stores in one transaction
    /// ([`BATCH`]).
    pub batch_size: usize,
    /// `connections.per_job`: concurrent range requests per job.
    pub connections_per_job: usize,
    /// `connections.per_host` and `connections.global`: concurrent range
    /// requests to one host, and overall, across jobs. Read once, as the
    /// engine starts.
    pub connections_per_host: usize,
    pub connections_global: usize,
    /// `connections.min_segment`: the smallest range worth a connection.
    pub min_segment: u64,
    /// `connections.read_timeout`: how long a server may send nothing,
    /// while a response or the next body bytes are due, before the request
    /// fails and is retried.
    pub read_timeout: Duration,
    /// `connections.stall_after`: how long a connection may receive nothing
    /// before it shows as stalled; shorter than the read timeout.
    pub stall_after: Duration,
    /// `resume.on_remote_change`.
    pub on_remote_change: RemoteChange,
    /// `storage.preallocate`.
    pub preallocate: Preallocate,
    /// `storage.conflict`: what a job does when a file already has its name.
    pub conflict: ConflictPolicy,
    /// `checksum.sidecar_discovery`: whether `job.probe` looks for a
    /// checksum file published next to the URL.
    pub sidecar_discovery: bool,
    /// `history.retention`: how long finished jobs stay in the history.
    pub history_retention: Retention,
    /// How the retention pass paces itself.
    pub retention_pace: Pace,
    /// `clipboard.enabled` and `clipboard.extensions`: kept here for the
    /// desktop app, which watches the clipboard.
    pub clipboard_enabled: bool,
    pub clipboard_extensions: Vec<String>,
    /// `update.check` and `update.channel`: kept here for the desktop app,
    /// which does the updating.
    pub update_check: bool,
    pub update_channel: UpdateChannel,
    /// `tls.insecure_hosts`: hosts whose certificates are not checked.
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
    /// `plugins.allow_sideload`: whether a plugin may be installed from a
    /// file (PLUGINS §9.2).
    pub allow_sideload: bool,
    pub tuning: Tuning,
}

/// How a transfer tunes its connections (ARCHITECTURE §7.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    /// How often each connection's speed is measured.
    pub sample_every: Duration,
    /// A connection under this share of the median speed, in percent, for
    /// `slow_for` hands its range to a new connection.
    pub slow_percent: u64,
    pub slow_for: Duration,
    /// How much, in percent, an added connection must raise the total
    /// speed to be kept.
    pub gain_percent: u64,
    /// The share of the file left, in permille, when the slowest range is raced.
    pub endgame_permille: u64,
    /// How much of the part verification reads and hashes at a time.
    pub hash_chunk: u64,
    /// The most a request asks for once the job's responses give content
    /// digests (ARCHITECTURE §7.6): a whole number of segment-map blocks,
    /// all lost when its response drops before its check.
    pub checked_piece: u64,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            sample_every: Duration::from_secs(1),
            slow_percent: 25,
            slow_for: Duration::from_secs(10),
            gain_percent: 5,
            endgame_permille: 20,
            hash_chunk: 4 * 1024 * 1024,
            checked_piece: 256 * bw_core::segment::BLOCK_SIZE,
        }
    }
}

impl Tuning {
    /// Why these values cannot run a transfer, if they cannot: a checked
    /// piece is a whole, non-zero number of segment-map blocks.
    pub(crate) fn invalid(&self) -> Option<String> {
        let block = bw_core::segment::BLOCK_SIZE;
        let is_whole_blocks = self.checked_piece > 0 && self.checked_piece.is_multiple_of(block);
        let problem = format!(
            "tuning checked_piece {} is not a whole number of {block}-byte blocks",
            self.checked_piece
        );
        (!is_whole_blocks).then_some(problem)
    }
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
            insecure_hosts: InsecureHosts::default(),
            proxy: ProxyKeys::default(),
            download_limit: None,
            limit_presets: DEFAULT_LIMIT_PRESETS.to_vec(),
            idle_exit: Some(Duration::from_secs(600)),
            allow_sideload: true,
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

/// The `proxy.*` keys as set.
#[derive(Clone, Debug)]
pub struct ProxyKeys {
    pub mode: ProxyMode,
    pub kind: ProxyKind,
    pub host: Option<Host<String>>,
    pub port: Option<u16>,
    pub remote_dns: bool,
    /// Kept for the proxy's sign-in, which is not built yet (F-2.5).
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
    /// The proxy settings connections are made under. Manual mode without
    /// a host and port never takes effect: the settings refuse it.
    pub(crate) fn settings(&self) -> ProxySettings {
        let using = match (self.mode, &self.host, self.port) {
            (ProxyMode::None, ..) => ProxyUse::None,
            (ProxyMode::Manual, Some(host), Some(port)) => ProxyUse::Manual(ManualProxy {
                kind: self.kind,
                host: host.clone(),
                port,
                remote_dns: self.remote_dns,
            }),
            _ => ProxyUse::System,
        };
        ProxySettings {
            using,
            bypass: self.bypass.clone(),
        }
    }
}
