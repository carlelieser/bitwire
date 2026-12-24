//! What the coordinator does with each turn: a connection that ended, a
//! permit that came, a backoff that is over.

use std::time::Instant;

use tokio::task::Id;

use super::{Connections, Turn};
use crate::actor::Halt;
use crate::caps::Permit;

impl Connections {
    pub fn on_turn(&mut self, turn: Turn, now: Instant) -> Result<(), Halt> {
        match turn {
            Turn::Ended(id, outcome) => self.on_ended(id, outcome, now),
            Turn::Permitted(permit) => {
                self.on_permitted(permit, now);
                Ok(())
            }
            Turn::Due => {
                self.on_due(now);
                Ok(())
            }
            Turn::Pressed => {
                self.on_pressed(now);
                Ok(())
            }
        }
    }

    /// Whether a change in who holds the caps' places would change what
    /// the job does: it wants more connections, and it waits in line or
    /// is held back.
    pub(super) fn is_pressed(&self) -> bool {
        let is_short = self.running() < self.allowed();
        is_short && (self.acquiring.is_some() || self.caps.is_held_back())
    }

    /// Leaves the line while a job that wants a connection holds none, and
    /// opens more once none does.
    fn on_pressed(&mut self, now: Instant) {
        if self.caps.is_held_back() {
            self.acquiring = None;
        }
        self.fill(now);
        self.publish();
    }

    /// Opens a connection with the permit waited for, unless the count
    /// has since dropped, or a job that wants a connection holds none: it
    /// gets the permit back.
    fn on_permitted(&mut self, permit: Permit, now: Instant) {
        self.acquiring = None;
        if self.caps.gives_way() {
            return;
        }
        let has_room = self.running() < self.allowed();
        if has_room && !self.is_quiet(now) && self.open_next(permit, now) {
            self.fill(now);
        }
        self.publish();
    }

    /// Hands the ended connection's slot on. A connection that failed
    /// while it still held a range is retried or fails the attempt, and the
    /// claims of a response it ended before checking are fetched again. A
    /// `Retry-After` quieted the job and its host before the connection
    /// let go of its permit.
    fn on_ended(&mut self, id: Id, outcome: Result<(), Halt>, now: Instant) -> Result<(), Halt> {
        let link = self.links.remove(&id).expect("every task has a link");
        match outcome {
            Err(halt) if link.read.rejected().is_some() => self.on_rejected(&link, halt)?,
            Err(halt) if !link.is_retired && !link.is_racer => self.on_failed(&link, halt, now)?,
            outcome => {
                self.requeue(&link);
                // The connection still writing the last claim ends on its
                // own; retiring it would let `close` cancel the write.
                if outcome.is_ok() && !link.segment.is_writing() {
                    self.retire_segment(&link.segment);
                }
            }
        }
        self.fill(now);
        self.publish();
        Ok(())
    }
}
