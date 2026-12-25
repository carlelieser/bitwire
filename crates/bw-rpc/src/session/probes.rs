//! Probes run on tasks of their own, so one waiting on a busy host holds up no
//! later call (ARCHITECTURE §9.2). Two run at once, as many as the add dialog
//! keeps out, and two more wait; a call past those is read once one is answered.

use std::sync::Arc;

use bw_core::api::Request;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;

use super::respond;
use crate::{ServerConfig, jobs};

pub(super) const PROBE: &str = "job.probe";
const RUNNING: usize = 2;
/// Running or waiting.
const OUT: usize = 4;

pub(super) struct Probes {
    config: Arc<ServerConfig>,
    outbound: mpsc::Sender<Vec<u8>>,
    running: Arc<Semaphore>,
    out: Arc<Semaphore>,
    /// Dropped with the connection, which ends them.
    tasks: JoinSet<()>,
}

impl Probes {
    pub(super) fn new(config: Arc<ServerConfig>, outbound: mpsc::Sender<Vec<u8>>) -> Self {
        Self {
            config,
            outbound,
            running: Arc::new(Semaphore::new(RUNNING)),
            out: Arc::new(Semaphore::new(OUT)),
            tasks: JoinSet::new(),
        }
    }

    /// While [`OUT`] are out it waits for one to be answered, or for the engine to stop.
    pub(super) async fn answer(&mut self, request: Request) {
        while self.tasks.try_join_next().is_some() {}
        let mut shutdown = self.config.shutdown.subscribe();
        let out = tokio::select! {
            out = Arc::clone(&self.out).acquire_owned() => out.expect("the semaphore is never closed"),
            _ = shutdown.wait_for(|is_set| *is_set) => return,
        };
        let running = Arc::clone(&self.running);
        let (config, outbound) = (Arc::clone(&self.config), self.outbound.clone());
        self.tasks.spawn(async move {
            let _out = out;
            let _running = running
                .acquire_owned()
                .await
                .expect("the semaphore is never closed");
            let outcome = jobs::probe(&config.engine, request.params).await;
            let Some(id) = request.id else { return };
            if let Ok(bytes) = serde_json::to_vec(&respond(id, outcome)) {
                drop(outbound.send(bytes).await);
            }
        });
    }
}
