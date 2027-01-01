//! Effects that need the engine, held until the run first connects to it
//! (activating a notification can start Bitwire).

use super::content::Effect;
use super::notifier::MAX_WAITING;

pub type Answered = (Effect, crate::activation::Given);

#[derive(Default)]
pub struct BeforeEngine {
    has_connected: bool,
    held: Vec<Answered>,
}

impl BeforeEngine {
    pub fn pass(&mut self, answered: Answered) -> Option<Answered> {
        if self.has_connected || !answered.0.needs_engine() {
            return Some(answered);
        }
        if self.held.len() < MAX_WAITING {
            self.held.push(answered);
        }
        None
    }

    /// From then on nothing waits, and a call that finds the engine gone says so.
    pub fn connected(&mut self) -> Vec<Answered> {
        self.has_connected = true;
        std::mem::take(&mut self.held)
    }
}
