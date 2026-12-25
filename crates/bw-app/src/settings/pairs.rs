//! The rules that keys are checked by together, each on the values in
//! effect after every layer (ARCHITECTURE §12.4): at start once every
//! stored key is read, and on each change; the proxy's on a change only.

use bw_core::api::settings::StartWarning;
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
    /// Checked at start, and refused by a change that breaks it. A rule
    /// that is not is refused only by a change of one of its keys: its
    /// broken state fails closed.
    pub is_checked_at_start: bool,
}

/// Every rule between keys, in the order a refusal names them.
pub(super) const PAIRS: [Pair; 4] = [
    Pair {
        keys: &["categories.builtin", "categories.user"],
        broken: |settings| distinct_names(&settings.categories).err().map(Broken::Category),
        is_checked_at_start: true,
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
        is_checked_at_start: true,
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
        is_checked_at_start: true,
    },
    Pair {
        keys: &[MODE.name, HOST.name, PORT.name],
        broken: |settings| super::proxy::conflict(settings).map(Broken::Conflict),
        is_checked_at_start: false,
    },
];

/// The first rule checked at start that `settings` break.
pub(super) fn first_broken(settings: &Settings) -> Option<Broken> {
    PAIRS
        .iter()
        .filter(|pair| pair.is_checked_at_start)
        .find_map(|pair| (pair.broken)(settings))
}

impl Resolved {
    /// The settings `stored` puts in effect in place of `before`, a change
    /// of the `changed` keys. Refuses them when they break a rule checked
    /// at start that `before` holds to, or another rule one of whose keys
    /// is `changed`; a rule checked at start that `before` already breaks,
    /// which only a layer no change writes can do, refuses no change.
    pub(super) fn change(
        &self,
        before: &Settings,
        stored: &Map<String, Value>,
        changed: &[&str],
    ) -> Result<Settings, AppError> {
        let next = self.build(stored)?;
        let mut refusable = PAIRS.iter().filter(|pair| is_refusable(pair, before, changed));
        match refusable.find_map(|pair| (pair.broken)(&next)) {
            Some(broken) => Err(self.pair_error(broken, stored)),
            None => Ok(next),
        }
    }

    /// Leaves out of `stored`, read in full, the values of each rule they
    /// break as a whole, so its keys take the layers' values or their
    /// defaults, and warns of each such rule once. A value left out while
    /// the policy fixes another of its rule's keys is listed in the
    /// policy's view too.
    pub(super) fn settle(&mut self, stored: &mut Map<String, Value>) -> Result<Vec<StartWarning>, AppError> {
        let mut warnings = Vec::new();
        for pair in PAIRS.iter().filter(|pair| pair.is_checked_at_start) {
            let is_stored = pair.keys.iter().any(|key| stored.contains_key(*key));
            if !is_stored || (pair.broken)(&self.build(stored)?).is_none() {
                continue;
            }
            self.note_overridden(pair.keys, stored);
            for key in pair.keys {
                stored.remove(*key);
            }
            warnings.push(refused(pair));
        }
        Ok(warnings)
    }

    /// The refusal of `broken`, naming its keys and, for two that
    /// disagree, where each value comes from with `stored` in effect.
    pub(super) fn pair_error(&self, broken: Broken, stored: &Map<String, Value>) -> AppError {
        match broken {
            Broken::Conflict(conflict) => self.conflict_error(&conflict, stored),
            Broken::Category(refusal) => AppError::Category(refusal),
        }
    }
}

/// Whether a change of the `changed` keys from `before` is refused when it
/// leaves `pair` broken.
fn is_refusable(pair: &Pair, before: &Settings, changed: &[&str]) -> bool {
    if pair.is_checked_at_start {
        return (pair.broken)(before).is_none();
    }
    pair.keys.iter().any(|key| changed.contains(key))
}

fn refused(pair: &Pair) -> StartWarning {
    StartWarning::SettingsPairRefused {
        keys: pair.keys.iter().map(|key| (*key).to_owned()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;
    use crate::settings::Layers;

    fn defaults() -> Settings {
        Settings::new(PathBuf::from("/downloads"))
    }

    fn stored(values: Value) -> Map<String, Value> {
        let Value::Object(values) = values else {
            panic!("an object");
        };
        values
    }

    #[test]
    fn every_pairs_defaults_hold_together() {
        for pair in &PAIRS {
            assert!((pair.broken)(&defaults()).is_none(), "{:?}", pair.keys);
        }
    }

    /// Flags, which no change writes, that make the timeouts disagree.
    fn timeouts_flagged_apart() -> Resolved {
        let flags = [
            ("connections.stall_after", "20s"),
            ("connections.read_timeout", "15s"),
        ];
        let layers = Layers {
            flags: flags
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .to_vec(),
            ..Layers::default()
        };
        Resolved::new(defaults(), layers).expect("each flag is of its kind")
    }

    #[test]
    fn a_change_beside_a_pair_a_fixed_layer_breaks_is_taken() {
        let resolved = timeouts_flagged_apart();
        let before = resolved.build(&Map::new()).expect("each value alone");

        let beside = stored(json!({ "retry.max_attempts": 3 }));
        let changed = resolved.change(&before, &beside, &["retry.max_attempts"]);

        assert_eq!(changed.expect("taken").max_attempts, 3);
    }

    #[test]
    fn a_change_that_breaks_another_pair_beside_a_broken_one_is_refused() {
        let resolved = timeouts_flagged_apart();
        let before = resolved.build(&Map::new()).expect("each value alone");

        let breaking = stored(json!({ "retry.base": "10m" }));
        let changed = resolved.change(&before, &breaking, &["retry.base"]);

        let Err(AppError::InvalidInput(reason)) = changed else {
            panic!("not refused as invalid input");
        };
        assert!(
            reason.contains("retry.base") && reason.contains("retry.cap"),
            "{reason}"
        );
    }
}
