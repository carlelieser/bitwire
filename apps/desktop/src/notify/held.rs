//! Effects that need the engine, held until the run first connects to it
//! (activating a notification can start Bitwire).

use super::content::Effect;
use super::notifier::MAX_WAITING;

#[derive(Default)]
pub struct BeforeEngine {
    has_connected: bool,
    held: Vec<Effect>,
}

impl BeforeEngine {
    pub fn pass(&mut self, effect: Effect) -> Option<Effect> {
        if self.has_connected || !effect.needs_engine() {
            return Some(effect);
        }
        if self.held.len() < MAX_WAITING {
            self.held.push(effect);
        }
        None
    }

    /// From then on nothing waits, and a call that finds the engine gone says so.
    pub fn connected(&mut self) -> Vec<Effect> {
        self.has_connected = true;
        std::mem::take(&mut self.held)
    }
}
