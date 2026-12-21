//! What notifications ask of the engine before the run first connects to
//! it, as when activating one started Bitwire: held until it is connected.

use super::content::Effect;
use super::notifier::MAX_WAITING;

#[derive(Default)]
pub struct BeforeEngine {
    has_connected: bool,
    /// Oldest first.
    held: Vec<Effect>,
}

impl BeforeEngine {
    /// `effect`, to run now; none when it waits for the engine.
    pub fn pass(&mut self, effect: Effect) -> Option<Effect> {
        if self.has_connected || !effect.needs_engine() {
            return Some(effect);
        }
        if self.held.len() < MAX_WAITING {
            self.held.push(effect);
        }
        None
    }

    /// The engine is connected: what waited for it, to run now. From then
    /// on nothing waits, and a call that finds the engine gone says so.
    pub fn connected(&mut self) -> Vec<Effect> {
        self.has_connected = true;
        std::mem::take(&mut self.held)
    }
}
