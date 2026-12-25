//! The rules that keys are checked by together, each on the values in
//! effect after every layer (ARCHITECTURE §12.4).

use bw_core::category::CategoryRefusal;
use serde_json::{Map, Value};

use super::categories::distinct_names;
use super::conflicts::Conflict;
use super::layers::Resolved;
use super::proxy::{HOST, MODE, PORT};
use crate::{AppError, Settings};

/// What a rule between keys finds wrong.
pub(super) enum Broken {
    Conflict(Conflict),
    Category(CategoryRefusal),
}

/// Keys whose values are checked together, and their rule.
pub(super) struct Pair {
    pub keys: &'static [&'static str],
    pub broken: fn(&Settings) -> Option<Broken>,
}

/// Every rule between keys, in the order a refusal names them.
pub(super) const PAIRS: [Pair; 4] = [
    Pair {
        keys: &["categories.builtin", "categories.user"],
        broken: |settings| distinct_names(&settings.categories).err().map(Broken::Category),
    },
    Pair {
        keys: &["retry.base", "retry.cap"],
        broken: |settings| {
            let is_broken = settings.retry_base > settings.retry_cap;
            is_broken.then_some(Broken::Conflict(Conflict {
                first: "retry.base",
                second: "retry.cap",
                reason: "is longer than",
                field: None,
            }))
        },
    },
    Pair {
        keys: &["connections.stall_after", "connections.read_timeout"],
        broken: |settings| {
            let is_broken = settings.stall_after >= settings.read_timeout;
            is_broken.then_some(Broken::Conflict(Conflict {
                first: "connections.stall_after",
                second: "connections.read_timeout",
                reason: "is not shorter than",
                field: None,
            }))
        },
    },
    Pair {
        keys: &[MODE.name, HOST.name, PORT.name],
        broken: |settings| super::proxy::conflict(settings).map(Broken::Conflict),
    },
];

/// The first rule `settings` break.
pub(super) fn first_broken(settings: &Settings) -> Option<Broken> {
    PAIRS.iter().find_map(|pair| (pair.broken)(settings))
}

impl Resolved {
    /// The refusal of `broken`, naming its keys and, for two that
    /// disagree, where each value comes from with `stored` in effect.
    pub(super) fn pair_error(&self, broken: Broken, stored: &Map<String, Value>) -> AppError {
        match broken {
            Broken::Conflict(conflict) => self.conflict_error(&conflict, stored),
            Broken::Category(refusal) => AppError::Category(refusal),
        }
    }
}
