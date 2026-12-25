//! The values stored by key: those in effect, and those a rule between
//! keys left out at start, whose rows stay (ARCHITECTURE §12.4).

use serde_json::{Map, Value};

use super::pairs::PAIRS;

/// What the store holds.
#[derive(Clone, Default)]
pub(super) struct Stored {
    /// Each value that is in effect, as its layer.
    pub values: Map<String, Value>,
    /// Each value of a rule that was left out at start.
    pub held: Map<String, Value>,
}

/// A change to the store: the values written and the keys forgotten.
#[derive(Default)]
pub(super) struct Edit {
    pub set: Map<String, Value>,
    pub removed: Vec<String>,
}

impl Edit {
    /// Every key the change writes or forgets.
    pub(super) fn keys(&self) -> Vec<String> {
        self.set.keys().chain(&self.removed).cloned().collect()
    }
}

impl Stored {
    /// The store once `edit` is made. A rule one of its keys belongs to is
    /// checked on what will be stored: its other keys' values left out at
    /// start come back, so a write that makes the stored rule hold brings
    /// it into effect whole.
    pub(super) fn after(&self, edit: &Edit) -> Self {
        let touched = edit.keys();
        let mut next = self.clone();
        let rules = PAIRS
            .iter()
            .filter(|pair| pair.keys.iter().any(|key| touched.iter().any(|name| name == key)));
        for key in rules.flat_map(|pair| pair.keys) {
            if let Some(value) = next.held.remove(*key) {
                next.values.insert((*key).to_owned(), value);
            }
        }
        next.values.extend(edit.set.clone());
        for key in &edit.removed {
            next.values.remove(key);
        }
        next
    }
}
