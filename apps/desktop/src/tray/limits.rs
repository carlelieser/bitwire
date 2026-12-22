//! The **Speed limit** submenu (FEATURES §5 "Tray and menu bar"): the limit in
//! effect and the presets, as the engine's settings say them.

use bw_core::api::Request;
use bw_core::api::settings::{SettingsChangedEvent, SettingsView};
use bw_core::units::parse_size;

use super::face::{Action, Entry};
use super::rate;

/// What `limits.download` and `limits.presets` come to, in bytes per second.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// `None` is unlimited.
    pub current: Option<u64>,
    /// Slowest first, as the engine keeps them.
    pub presets: Vec<u64>,
}

impl Limits {
    pub fn of(settings: &SettingsView) -> Self {
        Self {
            current: settings.download_limit.as_deref().and_then(parse_size),
            presets: settings
                .limit_presets
                .iter()
                .filter_map(|text| parse_size(text))
                .collect(),
        }
    }

    /// The limits a `settings.changed` notification tells of.
    pub fn from_event(event: &Request) -> Option<Self> {
        if event.method != "settings.changed" {
            return None;
        }
        let changed: SettingsChangedEvent = serde_json::from_value(event.params.clone()).ok()?;
        Some(Self::of(&changed.settings))
    }

    fn is_custom(&self) -> bool {
        self.current.is_some_and(|rate| !self.presets.contains(&rate))
    }
}

/// **Speed limit ▸**, its items chosen only while `is_connected`.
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
