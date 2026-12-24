//! What the engine says at start: where it listens, a `config.toml` it
//! does not read, and the settings it left out. A line that names an own
//! folder goes two ways (A-123): its `Display` is the log's copy, with the
//! home folder as `~`, and [`OwnLine::terminal`] is stderr's, in full.

use std::fmt;

use bw_core::api::settings::{IgnoredReason, IgnoredSetting, PolicyView, SettingLayer};
use bw_core::own_path::{Form, OwnLine, OwnPath};
use bw_core::paths;

use crate::EngineConfig;

/// Where the engine listens. stderr names the endpoint; the log's copy
/// names the record that holds it, never the endpoint, whose name outside
/// the data folder is a hash of that folder's path, so of the account
/// name (A-141).
pub struct Listening {
    endpoint: OwnPath,
    record: OwnPath,
}

impl Listening {
    pub fn of(config: &EngineConfig) -> Self {
        let roots = config.roots();
        Self {
            endpoint: roots.endpoint(),
            record: roots.data().join(paths::ENDPOINT_RECORD),
        }
    }
}

impl OwnLine for Listening {
    fn write_line(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result {
        match form {
            Form::Logged => write!(
                formatter,
                "listening on the endpoint {} records",
                self.record.shown(form)
            ),
            Form::Full => write!(formatter, "listening on {}", self.endpoint.shown(form)),
        }
    }
}

/// The log's copy.
impl fmt::Display for Listening {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_line(formatter, Form::Logged)
    }
}

/// A `config.toml` left in the data folder, which is not read once the
/// settings folder is another; it is neither moved nor deleted.
pub struct OldConfig {
    old: OwnPath,
    current: OwnPath,
}

impl OldConfig {
    /// The notice, when `config` leaves such a file unread.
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

/// The log's copy.
impl fmt::Display for OldConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_line(formatter, Form::Logged)
    }
}

/// One line per entry the managed policy names that is not in effect.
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
