//! A setting's entry in the table of keys ([`KEYS`]) and its lookup by
//! name.

use serde_json::Value;

use super::parse::Refusal;
pub(crate) use super::table::KEYS;
use crate::Settings;

pub(crate) use bw_core::api::settings::SettingKind as Kind;

pub(crate) struct Key {
    pub name: &'static str,
    pub kind: Kind,
    /// A reset of every key leaves it as it is; only a reset that names it
    /// clears it.
    pub kept_by_reset_all: bool,
    /// Checks `value` and puts it in effect.
    pub set: fn(&mut Settings, &Value) -> Result<(), Refusal>,
}

pub(crate) fn key(name: &str) -> Option<&'static Key> {
    KEYS.iter().find(|key| key.name == name)
}

#[cfg(test)]
mod tests {
    use bw_core::api::settings::{SETTING_DIAGNOSTICS, SETTING_KINDS};

    use super::*;

    #[test]
    fn the_keys_are_those_the_command_line_writes_as_text() {
        let keys: Vec<_> = KEYS.iter().map(|key| (key.name, key.kind)).collect();

        assert_eq!(keys, SETTING_KINDS);
    }

    #[test]
    fn every_key_says_how_a_diagnostics_report_shows_it() {
        let keys: Vec<_> = KEYS.iter().map(|key| key.name).collect();

        let classified: Vec<_> = SETTING_DIAGNOSTICS.iter().map(|(name, _)| *name).collect();

        assert_eq!(classified, keys, "a key with no class, or a class with no key");
    }
}
