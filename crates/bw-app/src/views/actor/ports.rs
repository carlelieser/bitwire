//! What a view's actor reads and where it logs, built by the engine, which
//! owns the one [`Rebuilds`] its views share.

use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::ports::{ClockPort, RandomPort, StatePort};
use tokio::sync::broadcast;

use super::turn::Rebuilds;
use crate::Engine;
use crate::views::key::Reading;

/// What a view's actor reads, and where it writes its log lines.
#[derive(Clone)]
pub struct ViewPorts {
    pub state: Arc<dyn StatePort>,
    pub clock: Arc<dyn ClockPort>,
    pub readings: Arc<dyn Readings>,
    /// The jitter of the wait after a failed read.
    pub random: Arc<dyn RandomPort>,
    /// The engine's log, one line each.
    pub warnings: broadcast::Sender<String>,
    pub rebuilds: Rebuilds,
}

/// The engine's latest measurement of each job's transfer, which a sort by
/// a live value reads; none for a job it has not measured.
pub trait Readings: Send + Sync {
    fn reading(&self, job: JobId) -> Option<Reading>;
}

impl Engine {
    /// The ports of a view over this engine's store, clock, randomness and
    /// log, sharing its turns to read whole with every other view.
    pub fn view_ports(&self, readings: Arc<dyn Readings>) -> ViewPorts {
        let jobs = &self.core.shared.jobs;
        ViewPorts {
            state: Arc::clone(&jobs.state),
            clock: Arc::clone(&jobs.clock),
            readings,
            random: Arc::clone(&self.core.shared.random),
            warnings: self.core.warnings.sender(),
            rebuilds: self.core.rebuilds.clone(),
        }
    }
}
