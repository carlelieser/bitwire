//! A line that names an own folder has two copies: its `Display` is the
//! log's, with the home folder as `~`, and [`OwnLine::terminal`] is
//! stderr's, in full.

use std::fmt;

use bw_core::api::settings::{IgnoredReason, IgnoredSetting, PolicyView, SettingLayer};
use bw_core::own_path::{Form, OwnLine, OwnPath};
use bw_core::paths;

use crate::EngineConfig;

/// The log's copy names the record that holds the endpoint, never the
/// endpoint, whose name is a hash of the data folder's path and so of the
/// account name.
pub struct Listening(OwnPath);

impl Listening {
    pub fn of(config: &EngineConfig) -> Self {
        Self(config.roots().endpoint())
    }
}

impl OwnLine for Listening {
    fn write_line(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result {
        write!(formatter, "listening on {}", self.0.shown(form))
    }
}

impl fmt::Display for Listening {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_line(formatter, Form::Logged)
    }
}

/// Not read once the settings folder is another; it is neither moved nor
/// deleted.
pub struct OldConfig {
    old: OwnPath,
    current: OwnPath,
}

impl OldConfig {
    pub fn of(config: &EngineConfig) -> Option<Self> {
        let roots = config.roots();
        let old = roots.data().join(paths::CONFIG_FILE);
        let is_unread = config.config_dir() != config.data_dir() && old.full().is_file();
        is_unread.then(|| Self {
            old,
            current: roots.config().join(paths::CONFIG_FILE),
        })
    }
}

impl OwnLine for OldConfig {
    fn write_line(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result {
        let (old, current) = (self.old.shown(form), self.current.shown(form));
        write!(
            formatter,
            "notice: {old} is not read; settings come from {current}"
        )
    }
}

impl fmt::Display for OldConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_line(formatter, Form::Logged)
    }
}

pub fn policy_notices(policy: &PolicyView) -> Vec<String> {
    policy
        .ignored_keys
        .iter()
        .map(|ignored| notice(&policy.origin, ignored))
        .collect()
}

fn notice(origin: &str, ignored: &IgnoredSetting) -> String {
    let key = &ignored.key;
    match ignored.reason {
        IgnoredReason::NoSuchSetting => {
            format!("managed policy {origin}: {key} is not a setting of this version and is ignored")
        }
        IgnoredReason::ConflictsWithPolicy => {
            let layer = layer_name(ignored.layer);
            format!("managed policy {origin}: {key} from {layer} conflicts with the policy and is ignored")
        }
    }
}

fn layer_name(layer: SettingLayer) -> &'static str {
    match layer {
        SettingLayer::Default => "the defaults",
        SettingLayer::File => "config.toml",
        SettingLayer::Stored => "the stored settings",
        SettingLayer::Environment => "a variable",
        SettingLayer::Flag => "a flag",
        SettingLayer::Policy => "the policy",
    }
}
