//! `plugin.*` (PLUGINS §8), listed after the other methods.

use super::{Method, inline, method, reference};
use bw_core::api::Scope;
use bw_core::api::plugin::{
    PluginCapabilityParams, PluginDone, PluginIdParams, PluginInspectParams, PluginInspectResult,
    PluginInstallParams, PluginListResult, PluginLogsResult, PluginUninstallParams,
};

pub const PLUGIN_METHODS: [Method; 9] = [
    Method {
        result: reference::<PluginListResult>,
        ..method("plugin.list", "Every installed plugin.", Scope::Admin)
    },
    Method {
        params: Some(inline::<PluginInspectParams>),
        result: reference::<PluginInspectResult>,
        ..method(
            "plugin.inspect",
            "Reads and checks a package file without installing it or running its code.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<PluginInstallParams>),
        result: reference::<PluginDone>,
        ..method(
            "plugin.install",
            "Installs a package file if it still has the packageHash plugin.inspect gave, granting what it requires, and starts it.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<PluginUninstallParams>),
        result: reference::<PluginDone>,
        ..method(
            "plugin.uninstall",
            "Removes a plugin with its package and its stored data.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<PluginIdParams>),
        result: reference::<PluginDone>,
        ..method("plugin.enable", "Starts a plugin and keeps it on.", Scope::Admin)
    },
    Method {
        params: Some(inline::<PluginIdParams>),
        result: reference::<PluginDone>,
        ..method("plugin.disable", "Stops a plugin and keeps it off.", Scope::Admin)
    },
    Method {
        params: Some(inline::<PluginCapabilityParams>),
        result: reference::<PluginDone>,
        ..method(
            "plugin.grant",
            "Grants a capability the plugin's manifest asks for.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<PluginCapabilityParams>),
        result: reference::<PluginDone>,
        ..method(
            "plugin.revoke",
            "Takes back a capability; a running plugin restarts without it.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<PluginIdParams>),
        result: reference::<PluginLogsResult>,
        ..method(
            "plugin.logs",
            "A plugin's log since the engine started, and its counters.",
            Scope::Admin,
        )
    },
];
