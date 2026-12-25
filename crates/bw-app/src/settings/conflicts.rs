//! Keys whose values must agree with each other, and what happens when a
//! lower layer's value disagrees with one the policy fixes (ARCHITECTURE
//! §12.4).

use bw_core::api::settings::{SettingLayer, SettingSource};
use bw_core::proxy::ProxyField;
use serde_json::{Map, Value};

use super::layers::Resolved;
use crate::error::ConfigRefusal;
use crate::{AppError, Settings};

/// Two keys whose values are the wrong way round.
pub(super) struct Conflict {
    pub first: &'static str,
    pub second: &'static str,
    /// What `first` must not be to `second`.
    pub reason: &'static str,
    /// The proxy key a refusal names in its data, if any.
    pub field: Option<ProxyField>,
}

impl Conflict {
    fn involves(&self, name: &str) -> bool {
        self.first == name || self.second == name
    }

    fn other(&self, name: &str) -> &'static str {
        if self.first == name {
            self.second
        } else {
            self.first
        }
    }
}

/// The first pair of keys in `settings` that disagree, but for the
/// proxy's, which only a change is refused for.
pub(super) fn find(settings: &Settings) -> Option<Conflict> {
    if settings.retry_base > settings.retry_cap {
        return Some(Conflict {
            first: "retry.base",
            second: "retry.cap",
            reason: "is longer than",
            field: None,
        });
    }
    if settings.stall_after >= settings.read_timeout {
        return Some(Conflict {
            first: "connections.stall_after",
            second: "connections.read_timeout",
            reason: "is not shorter than",
            field: None,
        });
    }
    None
}

impl Resolved {
    /// Refuses a change from `current` to `next` that takes the proxy in
    /// effect into manual mode without its host or port; a change that
    /// finds it so already stands, and the proxy fails closed.
    pub(super) fn check_proxy_change(
        &self,
        current: &Settings,
        next: &Settings,
        stored: &Map<String, Value>,
    ) -> Result<(), AppError> {
        let Some(conflict) = super::proxy::conflict(next) else {
            return Ok(());
        };
        match super::proxy::conflict(current) {
            Some(_) => Ok(()),
            None => Err(self.conflict_error(&conflict, stored)),
        }
    }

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

    /// Lists a stored value `stored` holds for `name` that disagrees with a
    /// key the policy fixes, so it is left out.
    pub(super) fn note_overridden(&mut self, name: &str, stored: &Map<String, Value>) {
        let Ok(settings) = self.build(stored) else {
            return;
        };
        let is_overridden = find(&settings)
            .filter(|conflict| conflict.involves(name))
            .is_some_and(|conflict| self.is_fixed(conflict.other(name)));
        if is_overridden {
            self.policy.ignore(name, SettingLayer::Stored);
        }
    }

    /// The error for `conflict`, naming both keys and where each value
    /// comes from; one with a proxy field names it, wherever the values
    /// come from, as only a change is refused for it.
    pub(super) fn conflict_error(&self, conflict: &Conflict, stored: &Map<String, Value>) -> AppError {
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
        if a.layer == SettingLayer::File || b.layer == SettingLayer::File {
            return AppError::InvalidConfigFile(ConfigRefusal { at: None, message });
        }
        AppError::InvalidInput(message)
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
        (None, SettingLayer::Stored) => "the stored settings".to_owned(),
        (None, _) => "the default".to_owned(),
    }
}
