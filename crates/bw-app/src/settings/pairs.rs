//! The rules that keys are checked by together, each on the values in
//! effect after every layer (ARCHITECTURE §12.4): at start once every
//! stored key is read, and on each change; the proxy's on a change only.

use bw_core::api::settings::{PairMember, SettingSource, StartWarning};
use bw_core::category::CategoryRefusal;
use bw_core::units::format_duration;
use serde_json::{Map, Value};

use super::categories::{distinct_names, set_aside};
use super::conflicts::{Conflict, Moment};
use super::layers::Resolved;
use super::proxy::{HOST, MODE, PORT};
use super::stored::Stored;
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
    /// Checked at start. A rule that is not can start broken, and its
    /// broken state fails closed.
    pub is_checked_at_start: bool,
    /// A rule that does not leave stored values out when they break it:
    /// what breaks it is set aside, and only a write of its keys is
    /// refused for it.
    pub is_set_aside: bool,
}

/// Every rule between keys, in the order a refusal names them.
pub(super) const PAIRS: [Pair; 4] = [
    Pair {
        keys: &["categories.builtin", "categories.user"],
        broken: |settings| distinct_names(&settings.categories).err().map(Broken::Category),
        is_checked_at_start: false,
        is_set_aside: true,
    },
    Pair {
        keys: &["retry.base", "retry.cap"],
        broken: |settings| {
            let is_broken = settings.retry_base > settings.retry_cap;
            let values = [settings.retry_base, settings.retry_cap].map(format_duration);
            is_broken.then(|| Broken::Conflict(valued("retry.base", "must not exceed", "retry.cap", values)))
        },
        is_checked_at_start: true,
        is_set_aside: false,
    },
    Pair {
        keys: &["connections.stall_after", "connections.read_timeout"],
        broken: |settings| {
            let is_broken = settings.stall_after >= settings.read_timeout;
            let values = [settings.stall_after, settings.read_timeout].map(format_duration);
            let (first, second) = ("connections.stall_after", "connections.read_timeout");
            is_broken.then(|| Broken::Conflict(valued(first, "must be shorter than", second, values)))
        },
        is_checked_at_start: true,
        is_set_aside: false,
    },
    Pair {
        keys: &[MODE.name, HOST.name, PORT.name],
        broken: |settings| super::proxy::conflict(settings).map(Broken::Conflict),
        is_checked_at_start: false,
        is_set_aside: false,
    },
];

fn valued(first: &'static str, reason: &'static str, second: &'static str, values: [String; 2]) -> Conflict {
    Conflict {
        first,
        second,
        reason,
        field: None,
        values: Some(values),
    }
}

/// The settings in effect, and the names of the person's categories that
/// a built-in one was set aside for.
pub(super) struct Effect {
    pub settings: Settings,
    pub aside: Vec<String>,
}

impl Effect {
    pub(super) fn of(mut settings: Settings) -> Self {
        let aside = set_aside(&mut settings.categories);
        Self { settings, aside }
    }
}

/// The first rule checked at start that `settings` break.
pub(super) fn first_broken(settings: &Settings) -> Option<Broken> {
    PAIRS
        .iter()
        .filter(|pair| pair.is_checked_at_start)
        .find_map(|pair| (pair.broken)(settings))
}

/// What a start or a change left out: each rule's stored keys `held` back,
/// and the person's categories that a built-in one was set aside for.
pub(super) fn warnings(stored: &Stored, effect: &Effect, layers: &Resolved) -> Vec<StartWarning> {
    let refused = PAIRS.iter().filter_map(|pair| {
        let keys: Vec<String> = pair
            .keys
            .iter()
            .filter(|key| stored.held.contains_key(**key))
            .map(|key| (*key).to_owned())
            .collect();
        let other = beside(pair, &keys, effect, |key| layers.source(key, &stored.values));
        (!keys.is_empty()).then_some(StartWarning::SettingsPairRefused { keys, other })
    });
    let aside = &effect.aside;
    let set_aside =
        (!aside.is_empty()).then(|| StartWarning::BuiltinCategorySetAside { names: aside.clone() });
    refused.chain(set_aside).collect()
}

/// The other key of a two-key rule when only one of its keys was left out:
/// its value in effect and where that comes from.
fn beside(
    pair: &Pair,
    left_out: &[String],
    effect: &Effect,
    source: impl Fn(&str) -> SettingSource,
) -> Option<PairMember> {
    let [first, second] = pair.keys else {
        return None;
    };
    let key = match left_out {
        [only] if only == first => second,
        [only] if only == second => first,
        _ => return None,
    };
    let key: &str = key;
    let value = shown(&effect.settings, key)?;
    Some(PairMember {
        key: (*key).to_owned(),
        value,
        source: source(key),
    })
}

/// A key's value in effect as `settings.get` shows it, for the keys of the
/// rules that quote one.
fn shown(settings: &Settings, key: &str) -> Option<String> {
    let value = match key {
        "retry.base" => settings.retry_base,
        "retry.cap" => settings.retry_cap,
        "connections.stall_after" => settings.stall_after,
        "connections.read_timeout" => settings.read_timeout,
        _ => return None,
    };
    Some(format_duration(value))
}

impl Resolved {
    /// The settings `next`, the stored values after a change that wrote or
    /// forgot `touched`, puts in effect in place of `before`. Refuses them
    /// when they break a rule that `before` holds to; a rule `before`
    /// already breaks, which only a layer no change writes or stored
    /// values that no longer load can do, refuses no change. A rule that
    /// is set aside is refused only for a change of its keys.
    pub(super) fn change(
        &self,
        before: &Settings,
        next: &Map<String, Value>,
        touched: &[String],
    ) -> Result<Effect, AppError> {
        let whole = self.build(next)?;
        let is_touched = |pair: &Pair| pair.keys.iter().any(|key| touched.iter().any(|name| name == key));
        let is_refusable =
            |pair: &&Pair| (pair.broken)(before).is_none() && (!pair.is_set_aside || is_touched(pair));
        match PAIRS
            .iter()
            .filter(is_refusable)
            .find_map(|pair| (pair.broken)(&whole))
        {
            Some(Broken::Conflict(conflict)) => Err(self.write_error(&conflict, next, touched)),
            Some(Broken::Category(refusal)) => Err(AppError::Category(refusal)),
            None => Ok(Effect::of(whole)),
        }
    }

    /// Leaves out of `stored`, read in full, the values of each rule they
    /// break as a whole, so its keys take the layers' values or their
    /// defaults, and returns them: the rows stay stored, and a write of
    /// one of the rule's keys checks them again. A value left out while
    /// the policy fixes another of its rule's keys is listed in the
    /// policy's view too.
    pub(super) fn settle(&mut self, stored: &mut Map<String, Value>) -> Result<Map<String, Value>, AppError> {
        let mut held = Map::new();
        for pair in PAIRS.iter().filter(|pair| pair.is_checked_at_start) {
            let is_stored = pair.keys.iter().any(|key| stored.contains_key(*key));
            if !is_stored || (pair.broken)(&self.build(stored)?).is_none() {
                continue;
            }
            self.note_overridden(pair.keys, stored);
            for key in pair.keys {
                if let Some(value) = stored.remove(*key) {
                    held.insert((*key).to_owned(), value);
                }
            }
        }
        Ok(held)
    }

    /// The refusal of `broken`, naming its keys and, for two that
    /// disagree, where each value comes from with `stored` in effect.
    pub(super) fn pair_error(&self, broken: Broken, stored: &Map<String, Value>, moment: Moment) -> AppError {
        match broken {
            Broken::Conflict(conflict) => self.conflict_error(&conflict, stored, moment),
            Broken::Category(refusal) => AppError::Category(refusal),
        }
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
        let changed = resolved.change(&before, &beside, &["retry.max_attempts".to_owned()]);

        assert_eq!(changed.expect("taken").settings.max_attempts, 3);
    }

    #[test]
    fn a_change_that_breaks_another_pair_beside_a_broken_one_is_refused() {
        let resolved = timeouts_flagged_apart();
        let before = resolved.build(&Map::new()).expect("each value alone");

        let breaking = stored(json!({ "retry.base": "10m" }));
        let changed = resolved.change(&before, &breaking, &["retry.base".to_owned()]);

        let Err(AppError::Pair { reason, .. }) = changed else {
            panic!("not refused as a pair");
        };
        assert!(
            reason.contains("retry.base") && reason.contains("retry.cap"),
            "{reason}"
        );
    }
}
