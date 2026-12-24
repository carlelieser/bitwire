// The plugin methods the preview's engine lists in `api.hello`: what main's
// engine serves, and what it will once the rest are built.

/** The `plugin.*` methods main's engine serves. */
export const MAIN_PLUGIN_METHODS: readonly string[] = ["plugin.disable", "plugin.enable", "plugin.grant", "plugin.inspect", "plugin.install", "plugin.list", "plugin.logs", "plugin.revoke", "plugin.uninstall"];

/** Every `plugin.*` method PLUGINS §7.5 names for the Plugins section. */
export const FULL_PLUGIN_METHODS: readonly string[] = [...MAIN_PLUGIN_METHODS, "plugin.getSettings", "plugin.invoke", "plugin.options", "plugin.run", "plugin.setSettings", "plugin.ui", "plugin.update"].sort();
