// The desktop app's plugin gateway: the one place the engine's `plugin.*`
// methods will be called from `EngineApi` once `pnpm gen:rpc` writes them.
// The engine has none yet, so this gateway says plugins are unavailable and
// is never asked for anything; nothing of plugins shows.

import type { PluginGateway } from "./gateway";

function absent(method: string): () => Promise<never> {
  return () => Promise.reject(new Error(`${method} is not in this engine's API yet, so no plugin call can be made`));
}

/** No plugins: every surface reads `isAvailable` first and stays as it was. */
export function engineGateway(): PluginGateway {
  return {
    isAvailable: false,
    list: absent("plugin.list"),
    ui: absent("plugin.ui"),
    options: absent("plugin.options"),
    invoke: absent("plugin.invoke"),
    getSettings: absent("plugin.getSettings"),
    setSettings: absent("plugin.setSettings"),
    enable: absent("plugin.enable"),
    disable: absent("plugin.disable"),
    uninstall: absent("plugin.uninstall"),
    grant: absent("plugin.grant"),
    revoke: absent("plugin.revoke"),
    update: absent("plugin.update"),
    inspect: absent("plugin.inspect"),
    install: absent("plugin.install"),
    logs: absent("plugin.logs"),
    run: absent("plugin.run"),
    answer: absent("job.answer"),
    jobFields: () => ({}),
    probeFields: () => ({}),
    planSteps: absent("job.planSteps"),
    listen: () => () => undefined,
  };
}
