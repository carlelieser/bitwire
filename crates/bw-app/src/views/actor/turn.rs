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
    /// Takes a turn to read whole, reporting whether the wait dropped
    /// anything: an event taken in while waiting, or one waiting when
    /// the turn came, counts.
    pub(super) async fn take_turn(&mut self) -> (Option<Turn>, bool) {
        if self.is_gone {
            return (None, false);
        }
        let turn = self.ports.rebuilds.clone().turn();
        tokio::pin!(turn);
        let mut dropped = false;
        let taken = loop {
            tokio::select! {
                biased;
                _ = &mut self.closing => break None,
                turn = &mut turn => break Some(turn),
                event = self.events.recv() => {
                    if matches!(event, Err(RecvError::Closed)) {
                        break None;
                    }
                    dropped = true;
                }
            }
        };
        self.is_gone = taken.is_none();
        dropped |= self.skip_waiting();
        (taken, dropped)
    }

    /// The events waiting came before the read that follows.
    fn skip_waiting(&mut self) -> bool {
        let mut dropped = false;
        loop {
            match self.events.try_recv() {
                Ok(_) | Err(TryRecvError::Lagged(_)) => dropped = true,
                Err(TryRecvError::Empty | TryRecvError::Closed) => return dropped,
            }
        }
    }
}
