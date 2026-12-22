//! Calls answered on a task of their own, so a call that waits on a slow
//! volume holds up no later call on the connection (ARCHITECTURE §9.2).

use std::sync::Arc;

use bw_core::api::Request;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::respond;
use crate::{ServerConfig, names};

/// The methods answered apart.
pub(super) const APART: [&str; 1] = ["job.previewNames"];

/// One connection's calls answered apart.
pub(super) struct Apart {
    config: Arc<ServerConfig>,
    outbound: mpsc::Sender<Vec<u8>>,
    tasks: Vec<JoinHandle<()>>,
}

impl Apart {
    pub(super) fn new(config: Arc<ServerConfig>, outbound: mpsc::Sender<Vec<u8>>) -> Self {
        Self {
            config,
            outbound,
            tasks: Vec::new(),
        }
    }

    /// Answers `request` on a task of its own, which sends the response
    /// once it is ready, so later calls are answered meanwhile.
    pub(super) fn answer(&mut self, request: Request) {
        let config = Arc::clone(&self.config);
        let outbound = self.outbound.clone();
        self.tasks.retain(|task| !task.is_finished());
        self.tasks.push(tokio::spawn(async move {
            let outcome = names::preview(&config.engine, request.params).await;
            let Some(id) = request.id else { return };
            if let Ok(bytes) = serde_json::to_vec(&respond(id, outcome)) {
                drop(outbound.send(bytes).await);
            }
        }));
    }
}

impl Drop for Apart {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}
