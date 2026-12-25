//! The **Speed limit** submenu: the limit in
//! effect and the presets. The limit follows `engine.limits`, which the engine
//! sends on every change of the limit in effect, in bytes; the presets follow
//! `settings.changed`. `settings.get` gives both before the first event.

use bw_core::api::Request;
use bw_core::api::events::LimitsEvent;
use bw_core::api::settings::{SettingsChangedEvent, SettingsView};
use bw_core::units::parse_size;

use super::face::{Action, Entry};
use super::rate;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    pub current: Option<u64>,
    pub presets: Vec<u64>,
}

impl Limits {
    pub fn of(settings: &SettingsView) -> Self {
        Self {
            current: settings.limits.download.as_deref().and_then(parse_size),
            presets: settings
                .limits
                .presets
                .iter()
                .filter_map(|text| parse_size(text))
                .collect(),
        }
    }

    pub fn apply(&mut self, event: &Request) -> bool {
        let before = self.clone();
        match event.method.as_str() {
            "engine.limits" => {
                if let Ok(limits) = serde_json::from_value::<LimitsEvent>(event.params.clone()) {
                    self.current = limits.download;
                }
            }
            "settings.changed" => {
                if let Ok(changed) = serde_json::from_value::<SettingsChangedEvent>(event.params.clone()) {
                    self.presets = Self::of(&changed.settings).presets;
                }
            }
            _ => {}
        }
        *self != before
    }

    fn is_custom(&self) -> bool {
        self.current.is_some_and(|rate| !self.presets.contains(&rate))
    }
}

pub fn submenu(limits: &Limits, is_connected: bool) -> Entry {
    let choice = |text: &str, limit: Option<u64>| Entry::Check {
        text: text.to_owned(),
        action: is_connected.then_some(Action::SetLimit(limit)),
        is_checked: limits.current == limit && !limits.is_custom(),
    };
    let mut entries = vec![choice(rate::UNLIMITED, None)];
    entries.extend(
        limits
            .presets
            .iter()
            .map(|preset| choice(&rate::label(*preset), Some(*preset))),
    );
    entries.push(Entry::Separator);
    entries.push(Entry::Check {
        text: "Custom…".to_owned(),
        action: is_connected.then_some(Action::CustomLimit),
        is_checked: limits.is_custom(),
    });
    Entry::Submenu {
        text: "Speed limit".to_owned(),
        entries,
    }
}
