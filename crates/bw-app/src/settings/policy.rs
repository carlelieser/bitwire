//! The managed policy as the topmost settings layer (ARCHITECTURE §12.4).

use bw_core::api::settings::{IgnoredReason, IgnoredSetting, PolicyView, SettingLayer};
use bw_core::ports::ManagedPolicy;
use serde_json::Value;

use super::entries::from_text;
use super::keys::{Key, Kind, key};
use super::layers::{Entry, Origin};
use crate::AppError;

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
    /// the layers are applied, and refuses the start; so does text that is
    /// not of its key's kind.
    pub fn new(policy: Option<ManagedPolicy>) -> Result<Self, AppError> {
        let Some(policy) = policy else {
            return Ok(Self::default());
        };
        let origin = Origin::Policy(policy.origin.clone());
        let mut layer = Self {
            origin: Some(policy.origin),
            ..Self::default()
        };
        for (name, value) in policy.values {
            let entry = key(&name).map(|key| Entry {
                key,
                value: as_kind(key, value),
                origin: origin.clone(),
            });
            layer.keep(name, entry);
        }
        for (name, text) in policy.texts {
            let entry = key(&name)
                .map(|key| from_text(key, &text, origin.clone()))
                .transpose()?;
            layer.keep(name, entry);
        }
        Ok(layer)
    }

    /// `entry`, or `name` listed as a key this version has no setting for.
    fn keep(&mut self, name: String, entry: Option<Entry>) {
        match entry {
            Some(entry) => self.entries.push(entry),
            None => self.ignored.push(IgnoredSetting {
                key: name,
                layer: SettingLayer::Policy,
                reason: IgnoredReason::NoSuchSetting,
            }),
        }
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
