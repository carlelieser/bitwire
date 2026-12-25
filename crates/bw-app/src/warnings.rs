//! The engine's warnings: one line each, sent as they happen to the
//! process that runs the engine, for its log.

use std::sync::Mutex;

use tokio::sync::broadcast;

/// Warnings kept for a log writer that falls behind.
const WARNINGS_KEPT: usize = 16;

pub(crate) struct Warnings {
    sender: broadcast::Sender<String>,
    /// The receiver made with `sender`, for the first [`Warnings::receiver`].
    first: Mutex<Option<broadcast::Receiver<String>>>,
}

impl Warnings {
    pub fn new() -> Self {
        let (sender, first) = broadcast::channel(WARNINGS_KEPT);
        Self {
            sender,
            first: Mutex::new(Some(first)),
        }
    }

    /// Writes `warning` to the engine's log; with no writer listening, it
    /// is lost, which is no reason to fail the work that warns.
    pub fn send(&self, warning: String) {
        let _ = self.sender.send(warning);
    }

    /// The first call holds every line since the engine was created, up to
    /// the last `WARNINGS_KEPT`; a later call holds the lines from then on.
    pub fn receiver(&self) -> broadcast::Receiver<String> {
        let first = self.first.lock().expect("first warnings lock").take();
        first.unwrap_or_else(|| self.sender.subscribe())
    }
}
