use serde_json::{Map, Value};

use super::pairs::PAIRS;

#[derive(Clone, Default)]
pub(super) struct Stored {
    pub values: Map<String, Value>,
    /// Stored values a rule left out at start; their rows stay in the store.
    pub held: Map<String, Value>,
}

#[derive(Default)]
pub(super) struct Edit {
    pub set: Map<String, Value>,
    pub removed: Vec<String>,
}

impl Edit {
    pub(super) fn keys(&self) -> Vec<String> {
        self.set.keys().chain(&self.removed).cloned().collect()
    }
}

impl Stored {
    /// Held values of a rule the edit touches come back, so the rule is
    /// checked on what will be stored.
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
