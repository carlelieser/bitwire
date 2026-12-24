//! `job.probe` calls answered on tasks of their own, so a probe that waits
//! for a connection to a busy host holds up no later call on the
//! connection (ARCHITECTURE §9.2). Two run at once, as many as the add
//! dialog keeps out, and two more wait their turn behind them; a call past
//! those is read once one is answered. Every one ends with the connection,
//! as the client hangs up or the engine stops.

use std::sync::Arc;

use bw_core::api::Request;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;

use super::respond;
use crate::{ServerConfig, jobs};

/// The method answered here.
pub(super) const PROBE: &str = "job.probe";
/// Probes of one connection that run at once.
const RUNNING: usize = 2;
/// Probes of one connection running or waiting their turn.
const OUT: usize = 4;

/// One connection's probes.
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

    /// Answers `request` on a task of its own once the probes before it
    /// let it run. While as many as [`OUT`] are out it waits for one to be
    /// answered, or for the engine to stop.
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
