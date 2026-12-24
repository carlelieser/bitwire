//! Calls answered on a task of their own, so a call that waits on a slow
//! volume holds up no later call on the connection (ARCHITECTURE §9.2).
//! One preview runs at a time on a connection, and one newer one waits; a
//! newer still replaces the waiting one, which is refused as superseded.

use std::sync::{Arc, Mutex, MutexGuard};

use bw_core::api::{ErrorKind, Request, Response, RpcError};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::respond;
use crate::{ServerConfig, names};

/// The methods answered apart.
pub(super) const APART: [&str; 1] = ["job.previewNames"];

/// Where the previews' answers go.
#[derive(Clone)]
struct Replies {
    config: Arc<ServerConfig>,
    outbound: mpsc::Sender<Vec<u8>>,
}

impl Replies {
    async fn answer(&self, request: Request) {
        let outcome = names::preview(&self.config.engine, request.params).await;
        let Some(id) = request.id else { return };
        let max_bytes = self.config.bounds.max_message_bytes;
        if let Ok(bytes) = crate::frame::response_bytes(&respond(id, outcome), max_bytes) {
            drop(self.outbound.send(bytes).await);
        }
    }
}

/// Whether a preview runs, and the one that waits for it.
#[derive(Default)]
struct Queue {
    is_running: bool,
    waiting: Option<Request>,
}

#[derive(Default)]
struct Lane {
    queue: Mutex<Queue>,
}

impl Lane {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The preview to run next, if one waits; else the lane is free.
    fn next(&self) -> Option<Request> {
        let mut queue = self.lock();
        let next = queue.waiting.take();
        queue.is_running = next.is_some();
        next
    }
}

/// One connection's calls answered apart.
pub(super) struct Apart {
    replies: Replies,
    lane: Arc<Lane>,
    runner: Option<JoinHandle<()>>,
}

impl Apart {
    pub(super) fn new(config: Arc<ServerConfig>, outbound: mpsc::Sender<Vec<u8>>) -> Self {
        Self {
            replies: Replies { config, outbound },
            lane: Arc::default(),
            runner: None,
        }
    }

    /// Answers `request` on a task of its own once the preview running
    /// before it is answered, so later calls are answered meanwhile. The
    /// refusal of the preview it replaces, if one waited, is returned to
    /// be sent in turn.
    pub(super) fn answer(&mut self, request: Request) -> Option<Response> {
        let mut queue = self.lane.lock();
        if queue.is_running {
            let replaced = queue.waiting.replace(request)?;
            return replaced.id.map(|id| respond(id, Err(superseded())));
        }
        queue.is_running = true;
        drop(queue);
        let (replies, lane) = (self.replies.clone(), Arc::clone(&self.lane));
        self.runner = Some(tokio::spawn(async move {
            let mut next = Some(request);
            while let Some(request) = next {
                replies.answer(request).await;
                next = lane.next();
            }
        }));
        None
    }
}

/// The refusal of a preview a newer one replaced before it ran.
fn superseded() -> RpcError {
    RpcError::new(
        ErrorKind::Superseded,
        "a newer preview on this connection replaced this one before it ran",
    )
}

impl Drop for Apart {
    fn drop(&mut self) {
        if let Some(runner) = &self.runner {
            runner.abort();
        }
    }
}
