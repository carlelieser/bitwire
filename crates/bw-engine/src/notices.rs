//! What the engine says at start about the settings it left out.

use bw_core::api::settings::{IgnoredReason, IgnoredSetting, PolicyView, SettingLayer};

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
