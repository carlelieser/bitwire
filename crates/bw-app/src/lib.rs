//! Application use cases that orchestrate the domain through ports.
//!
//! Each job probes its source, fetches the ranges its segment map is
//! missing over several connections, and finalizes.

mod actor;
mod add;
mod bandwidth;
mod bulk;
mod caps;
mod category;
mod checkpoint;
mod claims;
mod commands;
mod contexts;
mod disk_full;
mod duplicates;
mod edit;
mod engine;
mod error;
mod fresh;
mod gateway;
mod halt;
mod history;
mod hosts;
mod idle;
mod inspect;
mod jobs;
mod lifecycle;
mod limits;
mod link_logins;
mod live;
mod log;
mod name;
mod owed_work;
mod part_check;
mod plan;
mod plugins;
mod progress;
mod published;
mod queue_order;
mod queues;
mod quiet;
mod random;
mod removals;
mod remove;
mod remove_batch;
mod remove_data;
mod remove_many;
mod request;
mod restore;
mod retention;
mod retry;
mod schedule;
mod segmented;
mod settings;
mod space;
mod startup;
mod stored_file;
mod torrent;
mod transfer;
mod unbound;
mod undo;
mod untouched;
mod verify;
mod version;
pub mod views;
mod whole;
mod written;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_core::api::settings::{RemoteChange, UpdateChannel};
use bw_core::category::Categories;
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{
    ClockPort, CredentialPort, EventSink, NetEnvPort, Preallocate, ProtocolPort, RandomPort, StatePort,
    StoragePort, TrackerPort, VerifyPort,
};
use bw_core::request::RequestOptions;
use bw_core::retention::Retention;

pub use add::{AddJob, Added, Batch, NewJob, PreviewRow, RowAnswer};
pub use bulk::{BATCH, Bulk, Refused, Skip, Skipped};
pub use duplicates::Duplicate;
pub use edit::JobChange;
pub use engine::Engine;
pub use error::AppError;
pub use jobs::Placement;
pub use live::{ConnectionInfo, ConnectionStatus, OpenConnections, Segments};
pub use owed_work::OwedAtStart;
pub use published::SIDECAR_DEADLINE;
pub use queue_order::QueuePlacement;
pub use queues::{NewQueue, QueueChange};
pub use random::SystemRandom;
pub use remove::{Data, Group, Removal};
pub use remove_many::RemovedJobs;
pub use request::{RequestChange, check_connections};
pub use retention::Pace;
pub use settings::{ConfigFile, Layers, refusal_of};
pub use torrent::{NewTorrent, TorrentRefusal, TorrentSource, TrackerOutcome, TrackerView};
pub use undo::Restored;

/// The adapters the engine runs on, chosen by the composition root.
#[derive(Clone)]
pub struct Ports {
    pub state: Arc<dyn StatePort>,
    pub storage: Arc<dyn StoragePort>,
    pub protocols: Vec<Arc<dyn ProtocolPort>>,
    pub clock: Arc<dyn ClockPort>,
    pub events: Arc<dyn EventSink>,
    pub net_env: Arc<dyn NetEnvPort>,
    /// Checksum algorithms; a checksum none of them computes is not enforced.
    pub verifiers: Vec<Arc<dyn VerifyPort>>,
    /// Holds the key that seals request contexts at rest.
    pub credentials: Arc<dyn CredentialPort>,
    pub random: Arc<dyn RandomPort>,
    /// The plugins the engine runs (PLUGINS §8).
    pub plugins: Arc<dyn bw_core::ports::PluginsPort>,
    /// Announces torrents to their trackers (FEATURES F-2.10).
    pub trackers: Arc<dyn TrackerPort>,
}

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
        }
    }
}
