use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::ports::{ClockPort, RandomPort, StatePort};
use tokio::sync::broadcast;

use super::turn::Rebuilds;
use crate::Engine;
use crate::views::key::Reading;

#[derive(Clone)]
pub struct ViewPorts {
    pub state: Arc<dyn StatePort>,
    pub clock: Arc<dyn ClockPort>,
    pub readings: Arc<dyn Readings>,
    pub random: Arc<dyn RandomPort>,
    pub warnings: broadcast::Sender<String>,
    pub rebuilds: Rebuilds,
}

pub trait Readings: Send + Sync {
    fn reading(&self, job: JobId) -> Option<Reading>;
}

impl Engine {
    pub fn view_ports(&self) -> ViewPorts {
        let jobs = &self.core.shared.jobs;
        ViewPorts {
            state: Arc::clone(&jobs.state),
            clock: Arc::clone(&jobs.clock),
            readings: jobs.latest_readings.clone() as Arc<dyn Readings>,
            random: Arc::clone(&self.core.shared.random),
            warnings: self.core.warnings.sender(),
            rebuilds: self.core.rebuilds.clone(),
        }
    }
}
