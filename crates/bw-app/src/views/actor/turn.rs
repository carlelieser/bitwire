//! Events that come during a wait are dropped, a loss among them too, since
//! the read after the wait covers them.

use std::sync::Arc;

use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::run::Actor;

const REBUILDS: usize = 4;

/// Bounds the records views hold while reading whole, however many read
/// together.
#[derive(Clone, Debug)]
pub struct Rebuilds(Arc<Semaphore>);

impl Rebuilds {
    pub(crate) fn new() -> Self {
        Self(Arc::new(Semaphore::new(REBUILDS)))
    }

    async fn turn(self) -> Option<OwnedSemaphorePermit> {
        self.0.acquire_owned().await.ok()
    }
}

/// None only when the turns were closed, which they never are.
pub(super) type Turn = Option<OwnedSemaphorePermit>;

impl Actor {
    pub(super) async fn take_turn(&mut self) -> Option<Turn> {
        if self.is_gone {
            return None;
        }
        let turn = self.ports.rebuilds.clone().turn();
        tokio::pin!(turn);
        let taken = loop {
            tokio::select! {
                biased;
                _ = &mut self.closing => break None,
                turn = &mut turn => break Some(turn),
                event = self.events.recv() => {
                    if matches!(event, Err(RecvError::Closed)) {
                        break None;
                    }
                }
            }
        };
        self.is_gone = taken.is_none();
        self.skip_waiting();
        taken
    }

    /// The events waiting came before the read that follows.
    fn skip_waiting(&mut self) {
        loop {
            match self.events.try_recv() {
                Ok(_) | Err(TryRecvError::Lagged(_)) => {}
                Err(TryRecvError::Empty | TryRecvError::Closed) => return,
            }
        }
    }
}
