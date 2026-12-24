use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What happened to a plugin, as `plugin.changed` reports it (PLUGINS §7.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PluginChange {
    Installed,
    Uninstalled,
    Enabled,
    Disabled,
    /// A new version, or new grants, took effect.
    Updated,
    Settings,
    /// It stopped running on its own: its `init` failed, or it faulted.
    Faulted,
    SignIn,
}
