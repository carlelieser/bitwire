//! Application use cases that orchestrate the domain through ports.
//!
//! Each job probes its source, fetches the ranges its segment map is
//! missing over several connections, and finalizes.

mod actor;
mod add;
mod bandwidth;
mod bulk;
mod caps;
mod capture;
mod category;
mod checkpoint;
mod claims;
mod commands;
mod contexts;
mod deadline;
mod diagnostics;
mod disk_full;
mod duplicates;
mod edit;
mod effective;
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
mod network_input;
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
mod remove_torrent;
mod request;
mod restore;
mod retention;
mod retry;
mod schedule;
mod segmented;
mod settings;
mod space;
mod start_warning;
mod startup;
mod stored_file;
mod torrent;
mod transfer;
mod tuning;
mod unbound;
mod undo;
mod untouched;
mod verify;
mod version;
pub mod views;
mod warnings;
mod whole;
mod written;

use std::sync::Arc;

use bw_core::instance::InstanceId;
use bw_core::ports::{
    ClockPort, CredentialPort, DrivesPort, EventSink, NetEnvPort, ProtocolPort, RandomPort, StatePort,
    StoragePort, TrackerPort, VerifyPort,
};

pub use add::{AddJob, Added, Batch, Facts, NewJob, PreviewRow, RowAnswer};
pub use bulk::{BATCH, Bulk, Refused, Skip, Skipped};
pub use capture::BrowserConnection;
pub use duplicates::Duplicate;
pub use edit::JobChange;
pub use effective::{ProxyKeys, Settings};
pub use engine::Engine;
pub use error::{AppError, ConfigRefusal, FolderRefusal, PasswordRefusal};
pub use jobs::Placement;
pub use link_logins::LoginWarning;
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
pub use settings::{ConfigFile, Layers, NotPrivate, refusal_of};
pub use space::Room;
pub use start_warning::StartWarning;
pub use torrent::{NewTorrent, TorrentRefusal, TorrentSource, TrackerOutcome, TrackerView};
pub use tuning::Tuning;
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
    /// Which drive letters are on another machine (#464).
    pub drives: Arc<dyn DrivesPort>,
    /// Checksum algorithms; a checksum none of them computes is not enforced.
    pub verifiers: Vec<Arc<dyn VerifyPort>>,
    /// Holds the key that seals request contexts at rest.
    pub credentials: Arc<dyn CredentialPort>,
    pub random: Arc<dyn RandomPort>,
    /// The plugins the engine runs (PLUGINS §8).
    pub plugins: Arc<dyn bw_core::ports::PluginsPort>,
    /// Announces torrents to their trackers (FEATURES F-2.10).
    pub trackers: Arc<dyn TrackerPort>,
    /// The data folder's id, which names this engine's secrets in the
    /// credential store, so two data folders never share one.
    pub instance: InstanceId,
}
