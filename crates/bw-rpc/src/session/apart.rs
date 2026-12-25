//! Answered on a task of their own, so a call that waits on a slow volume holds
//! up no later call (ARCHITECTURE §9.2). One preview runs at a time, and one
//! newer waits; a newer still replaces it, which is refused as superseded.

use std::sync::{Arc, Mutex, MutexGuard};

use bw_core::api::{ErrorKind, Request, Response, RpcError};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::respond;
use crate::{ServerConfig, names};

pub(super) const APART: [&str; 1] = ["job.previewNames"];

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

    /// `None` frees the lane.
    fn next(&self) -> Option<Request> {
        let mut queue = self.lock();
        let next = queue.waiting.take();
        queue.is_running = next.is_some();
        next
    }
}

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

    /// The refusal of the waiting preview this one replaces is returned to be
    /// sent in turn.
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
