//! The managed policy as the topmost settings layer (ARCHITECTURE §12.4).

use bw_core::api::settings::{IgnoredReason, IgnoredSetting, PolicyView, SettingLayer};
use bw_core::ports::ManagedPolicy;
use serde_json::Value;

use super::layers::{Entry, Origin};
use super::values::{Key, Kind, key};

/// What the policy sets, and what it names that this build has no setting
/// for.
#[derive(Default)]
pub(super) struct PolicyLayer {
    origin: Option<String>,
    pub entries: Vec<Entry>,
    ignored: Vec<IgnoredSetting>,
}

impl PolicyLayer {
    /// One entry per key the policy names that is a setting. A key that is
    /// not one is skipped and reported: a policy written for a newer
    /// version must not stop this one. A known key's value is checked when
    /// the layers are applied, and refuses the start.
    pub fn new(policy: Option<ManagedPolicy>) -> Self {
        let Some(policy) = policy else {
            return Self::default();
        };
        let mut layer = Self {
            origin: Some(policy.origin.clone()),
            ..Self::default()
        };
        for (name, value) in policy.values {
            match key(&name) {
                Some(key) => layer.entries.push(Entry {
                    key,
                    value: as_kind(key, value),
                    origin: Origin::Policy(policy.origin.clone()),
                }),
                None => layer.ignored.push(IgnoredSetting {
                    key: name,
                    layer: SettingLayer::Policy,
                    reason: IgnoredReason::NoSuchSetting,
                }),
            }
        }
        layer
    }

    pub fn view(&self) -> Option<PolicyView> {
        Some(PolicyView {
            origin: self.origin.clone()?,
            ignored_keys: self.ignored.clone(),
        })
    }

    /// Lists `name`, set by `layer`, as left out for disagreeing with a
    /// value the policy fixes.
    pub fn ignore(&mut self, name: &str, layer: SettingLayer) {
        self.ignored.push(IgnoredSetting {
            key: name.to_owned(),
            layer,
            reason: IgnoredReason::ConflictsWithPolicy,
        });
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.key.name == name)
    }
}

/// The registry has no boolean, so a switch may be 0 or 1.
fn as_kind(key: &Key, value: Value) -> Value {
    match (key.kind, value.as_u64()) {
        (Kind::Switch, Some(0)) => Value::Bool(false),
        (Kind::Switch, Some(1)) => Value::Bool(true),
        _ => value,
    }
}
