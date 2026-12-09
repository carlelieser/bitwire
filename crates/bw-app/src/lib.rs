//! Application use cases that orchestrate the domain through ports.
//!
//! Each job probes its source, fetches the ranges its segment map is
//! missing over several connections, and finalizes.

mod actor;
mod checkpoint;
mod engine;
mod error;
mod fresh;
mod halt;
mod inspect;
mod jobs;
mod name;
mod plan;
mod progress;
mod segmented;
mod startup;
mod transfer;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_core::ports::{ClockPort, EventSink, ProtocolPort, StatePort, StoragePort};

pub use engine::{AddJob, Engine};
pub use error::AppError;

/// The adapters the engine runs on, chosen by the composition root.
#[derive(Clone)]
pub struct Ports {
    pub state: Arc<dyn StatePort>,
    pub storage: Arc<dyn StoragePort>,
    pub protocols: Vec<Arc<dyn ProtocolPort>>,
    pub clock: Arc<dyn ClockPort>,
    pub events: Arc<dyn EventSink>,
}

/// Effective configuration the use cases read (ARCHITECTURE §12.4).
#[derive(Clone, Debug)]
pub struct Settings {
    /// `storage.default_dir`; must be absolute.
    pub default_dir: PathBuf,
    /// `retry.max_attempts`.
    pub max_attempts: u32,
    /// `retry.base` and `retry.cap`.
    pub retry_base: Duration,
    pub retry_cap: Duration,
    /// How often progress is checkpointed and published.
    pub checkpoint_interval: Duration,
    /// `connections.per_job`: concurrent range requests per job.
    pub connections_per_job: usize,
    /// `connections.min_segment`: the smallest range worth a connection.
    pub min_segment: u64,
}

impl Settings {
    pub fn new(default_dir: PathBuf) -> Self {
        Self {
            default_dir,
            max_attempts: 10,
            retry_base: Duration::from_secs(1),
            retry_cap: Duration::from_secs(300),
            checkpoint_interval: Duration::from_secs(1),
            connections_per_job: 8,
            min_segment: 1024 * 1024,
        }
    }
}
