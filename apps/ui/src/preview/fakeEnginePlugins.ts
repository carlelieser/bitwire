import type { EngineApi, PluginListResult, PluginLogsResult } from "../engine/rpc.gen";
import { refused } from "./refusals";

type PluginMethods = Pick<EngineApi, "pluginList" | "pluginInspect" | "pluginInstall" | "pluginUninstall" | "pluginEnable" | "pluginDisable" | "pluginGrant" | "pluginRevoke" | "pluginLogs">;

const unknown = (id: string) => refused({ kind: "not_found", pluginId: id }, `no plugin ${id} is installed`);
const noHost = () => refused({ kind: "plugin" }, "the preview runs no plugins");

export function fakeEnginePlugins(canSideload: () => boolean): PluginMethods {
  return {
    pluginList: async (): Promise<PluginListResult> => ({ plugins: [], canSideload: canSideload() }),
    pluginInspect: async () => Promise.reject(noHost()),
    pluginInstall: async () => Promise.reject(noHost()),
    pluginUninstall: async ({ id }) => Promise.reject(unknown(id)),
    pluginEnable: async ({ id }) => Promise.reject(unknown(id)),
    pluginDisable: async ({ id }) => Promise.reject(unknown(id)),
    pluginGrant: async ({ id }) => Promise.reject(unknown(id)),
    pluginRevoke: async ({ id }) => Promise.reject(unknown(id)),
    pluginLogs: async ({ id }): Promise<PluginLogsResult> => Promise.reject(unknown(id)),
  };
}
