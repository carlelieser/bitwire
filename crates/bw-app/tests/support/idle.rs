//! An engine's idle wait run on a task of its own, with the client count
//! the test sets, and the paused time it ended at.

use std::time::Duration;

use bw_app::{AddJob, Engine, Settings};
use bw_core::locator::Locator;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::{settings, within};

/// The `engine.idle_exit` the idle tests run with.
pub const GRACE: Duration = Duration::from_secs(60);

/// [`settings`] with [`GRACE`], checkpointing too rarely to wake the engine.
pub fn idle_settings() -> Settings {
    Settings {
        idle_exit: Some(GRACE),
        checkpoint_interval: Duration::from_secs(24 * 60 * 60),
        ..settings()
    }
}

pub fn add_of(url: &str) -> AddJob {
    AddJob {
        input: Locator::parse(url).expect("test URL"),
        directory: None,
        queue: None,
    }
}

pub struct IdleWait {
    pub clients: watch::Sender<usize>,
    done: JoinHandle<Instant>,
}

impl IdleWait {
    /// Starts `engine`'s idle wait with `clients` connected.
    pub fn start(engine: &Engine, clients: usize) -> Self {
        let clients = watch::Sender::new(clients);
        let engine = engine.clone();
        let counted = clients.subscribe();
        let done = tokio::spawn(async move {
            engine.until_idle(counted).await;
            Instant::now()
        });
        Self { clients, done }
    }

    /// When the wait ended, within paused time's patience.
    pub async fn ended_at(self) -> Instant {
        let ended = within(self.done).await.expect("the engine went idle");
        ended.expect("the idle wait does not panic")
    }

    /// Whether the wait is still going after paused time's patience.
    pub async fn is_still_waiting(&mut self) -> bool {
        within(&mut self.done).await.is_none()
    }
}
