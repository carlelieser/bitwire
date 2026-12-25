//! The turns views take to read their members whole, and a view's wait
//! for one: the events that come meanwhile are taken and dropped, a loss
//! among them too, since the read after the wait covers them; the client's
//! close ends the wait.

use std::sync::Arc;

use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::run::Actor;

/// How many views read their members whole at once.
const REBUILDS: usize = 4;

/// The turns of the views that share it to read their members whole,
/// [`REBUILDS`] at once, so the records they hold while reading stay
/// bounded however many views read together. The engine makes the one
/// its views share; a clone shares it too.
#[derive(Clone, Debug)]
pub struct Rebuilds(Arc<Semaphore>);

impl Rebuilds {
    pub(crate) fn new() -> Self {
        Self(Arc::new(Semaphore::new(REBUILDS)))
    }

    /// Waits for a turn, given back when the result drops.
    async fn turn(self) -> Option<OwnedSemaphorePermit> {
        self.0.acquire_owned().await.ok()
    }
}

/// A turn to read whole, given back when dropped; none when the turns
/// were closed, which they never are.
pub(super) type Turn = Option<OwnedSemaphorePermit>;

impl Actor {
    /// Waits for a turn to read the view whole, taking the events that
    /// come meanwhile and dropping them. None once the client closed the
    /// view, which gives up its place, or the engine's events ended.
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

    /// Drops the events waiting: they came before the read that follows.
    fn skip_waiting(&mut self) {
        loop {
            match self.events.try_recv() {
                Ok(_) | Err(TryRecvError::Lagged(_)) => {}
                Err(TryRecvError::Empty | TryRecvError::Closed) => return,
            }
        }
    }
}
