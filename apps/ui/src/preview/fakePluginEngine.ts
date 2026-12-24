// The preview's `plugin.*` answered from its plugin fake: the same plugins
// the gateway fake has, reached through the engine's methods so the real
// gateway runs over them. Which methods the engine serves is the
// scenario's list.

import type { EngineApi } from "../engine/rpc.gen";
import type { EventBus } from "./events";
import type { FakePlugins } from "./fakePlugins";

/** Handlers by the name the transport looks for, as `handlerName` spells it. */
export function pluginEngineMethods(fake: FakePlugins, bus: EventBus) {
  fake.listen((event) => bus.emit("plugin.changed", { change: event.change, id: event.id }));
  return {
    pluginList: () => fake.list(),
    pluginInspect: ({ path }: { path: string }) => fake.inspect(path),
    pluginInstall: async ({ path, packageHash }: { path: string; packageHash: string }) => (await fake.install(path, packageHash), {}),
    pluginUninstall: async ({ id }: { id: string }) => (await fake.uninstall(id), {}),
    pluginEnable: async ({ id }: { id: string }) => (await fake.enable(id), {}),
    pluginDisable: async ({ id }: { id: string }) => (await fake.disable(id), {}),
    pluginGrant: async ({ id, capability }: Parameters<EngineApi["pluginGrant"]>[0]) => (await fake.grant(id, capability), {}),
    pluginRevoke: async ({ id, capability }: Parameters<EngineApi["pluginRevoke"]>[0]) => (await fake.revoke(id, capability), {}),
    pluginLogs: () => fake.logs(),
    pluginUi: ({ id }: { id: string }) => fake.ui(id),
    pluginGetSettings: ({ id }: { id: string }) => fake.getSettings(id),
    pluginSetSettings: async ({ id, values }: { id: string; values: Record<string, unknown> }) => (await fake.setSettings(id, values), {}),
    pluginUpdate: async ({ id, version }: { id: string; version: string }) => (await fake.update(id, version), {}),
    pluginRun: async () => ({}),
  };
}
