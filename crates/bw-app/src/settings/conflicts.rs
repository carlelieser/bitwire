//! Keys whose values must agree with each other, and what happens when a
//! lower layer's value disagrees with one the policy fixes (ARCHITECTURE
//! §12.4).

use bw_core::api::settings::{PairMember, PairRefusal, SettingLayer, SettingSource};
use bw_core::proxy::ProxyField;
use serde_json::{Map, Value};

use super::layers::Resolved;
use super::pairs::{Broken, PAIRS};
use crate::error::ConfigRefusal;
use crate::{AppError, Settings};

/// When a pair of keys is found broken: the engine starting, which can
/// blame the file, or a write, which is the person's input.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Moment {
    Start,
    Write,
}

/// Two keys whose values are the wrong way round.
pub(super) struct Conflict {
    pub first: &'static str,
    pub second: &'static str,
    /// What `first` must not be to `second`.
    pub reason: &'static str,
    /// The proxy key a refusal names in its data, if any.
    pub field: Option<ProxyField>,
    /// The two values as `settings.get` shows them, for the pairs whose
    /// refusal quotes the other key's.
    pub values: Option<[String; 2]>,
}

/// The first pair of keys in `settings` that disagree, of the rules
/// checked at start.
pub(super) fn find(settings: &Settings) -> Option<Conflict> {
    PAIRS
        .iter()
        .filter(|pair| pair.is_checked_at_start)
        .filter_map(|pair| (pair.broken)(settings))
        .find_map(|broken| match broken {
            Broken::Conflict(conflict) => Some(conflict),
            Broken::Category(_) => None,
        })
}

impl Resolved {
    /// Drops the values of lower layers that disagree with a key the policy
    /// fixes, topmost layer first, and lists them: the policy wins and the
    /// engine starts. Two keys the policy fixes that disagree, or two
    /// that it does not, are left for `effective` to refuse.
    pub(super) fn drop_overridden(&mut self) -> Result<(), AppError> {
        loop {
            let settings = self.build(&Map::new())?;
            let Some(conflict) = find(&settings) else {
                return Ok(());
            };
            let Some(lower) = self.lower_than_policy(&conflict) else {
                return Ok(());
            };
            if !self.drop_topmost(lower) {
                return Ok(());
            }
        }
    }

    /// Lists each value `stored` holds for one of `keys`, which are
    /// checked together and left out, while the policy fixes another.
    pub(super) fn note_overridden(&mut self, keys: &[&str], stored: &Map<String, Value>) {
        let is_fixed_beside = |name: &str| keys.iter().any(|other| *other != name && self.is_fixed(other));
        let overridden: Vec<&str> = keys
            .iter()
            .copied()
            .filter(|name| stored.contains_key(*name) && is_fixed_beside(name))
            .collect();
        for name in overridden {
            self.policy.ignore(name, SettingLayer::Stored);
        }
    }

    /// The error for `conflict`, naming both keys and where each value
    /// comes from; one with a proxy field names it, wherever the values
    /// come from, as only a change is refused for it. At start a value
    /// from `config.toml` blames the file; a write never does.
    pub(super) fn conflict_error(
        &self,
        conflict: &Conflict,
        stored: &Map<String, Value>,
        moment: Moment,
    ) -> AppError {
        let (first, second) = (conflict.first, conflict.second);
        let reason = conflict.reason;
        let (a, b) = (self.source(first, stored), self.source(second, stored));
        if a.layer == SettingLayer::Policy && b.layer == SettingLayer::Policy {
            let origin = a.origin.unwrap_or_default();
            return AppError::InvalidPolicy(format!("{origin}: {first} {reason} {second}"));
        }
        let (from_a, from_b) = (describe(&a), describe(&b));
        let message = format!("{first} {reason} {second} ({first} from {from_a}, {second} from {from_b})");
        if let Some(field) = conflict.field {
            return AppError::Proxy {
                field,
                reason: message,
            };
        }
        let is_file_involved = a.layer == SettingLayer::File || b.layer == SettingLayer::File;
        if moment == Moment::Start && is_file_involved {
            return AppError::InvalidConfigFile(ConfigRefusal { at: None, message });
        }
        AppError::InvalidInput(message)
    }

    /// The refusal of a write of `written` that leaves `conflict`'s keys
    /// disagreeing: it names the key `written` does not, with its value
    /// and where the value comes from, as typed data too.
    pub(super) fn write_error(
        &self,
        conflict: &Conflict,
        stored: &Map<String, Value>,
        written: &[String],
    ) -> AppError {
        let Some([first_value, second_value]) = &conflict.values else {
            return self.conflict_error(conflict, stored, Moment::Write);
        };
        let is_written = |key: &str| written.iter().any(|name| name == key);
        let is_first_other = is_written(conflict.second) && !is_written(conflict.first);
        let (other, value) = if is_first_other {
            (conflict.first, first_value)
        } else {
            (conflict.second, second_value)
        };
        let source = self.source(other, stored);
        let (first, second, reason) = (conflict.first, conflict.second, conflict.reason);
        let from = describe(&source);
        AppError::Pair {
            reason: format!("{first} {reason} {second} ({value} from {from})"),
            refusal: Box::new(PairRefusal {
                keys: vec![first.to_owned(), second.to_owned()],
                other: PairMember {
                    key: other.to_owned(),
                    value: value.clone(),
                    source,
                },
            }),
        }
    }

    fn is_fixed(&self, name: &str) -> bool {
        self.policy.entry(name).is_some()
    }

    /// The key of `conflict` the policy does not fix, when it fixes the other.
    fn lower_than_policy(&self, conflict: &Conflict) -> Option<&'static str> {
        match (self.is_fixed(conflict.first), self.is_fixed(conflict.second)) {
            (true, false) => Some(conflict.second),
            (false, true) => Some(conflict.first),
            _ => None,
        }
    }

    /// Takes out the value of the topmost layer that sets `name` below the
    /// policy; false when no layer does.
    fn drop_topmost(&mut self, name: &str) -> bool {
        let named = |entry: &super::layers::Entry| entry.key.name == name;
        let entry = match self.above.iter().rposition(named) {
            Some(index) => self.above.remove(index),
            None => match self.below.iter().rposition(named) {
                Some(index) => self.below.remove(index),
                None => return false,
            },
        };
        self.policy.ignore(name, entry.origin.source().layer);
        true
    }
}

/// Where a value comes from; `config.toml` by its name, as the engine
/// names the file in each line's form.
fn describe(source: &SettingSource) -> String {
    match (&source.origin, source.layer) {
        (_, SettingLayer::File) => "config.toml".to_owned(),
        (Some(origin), _) => origin.clone(),
        (None, SettingLayer::Stored) => "your settings".to_owned(),
        (None, _) => "the default".to_owned(),
    }
}
