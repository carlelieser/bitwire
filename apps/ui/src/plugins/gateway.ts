// The one way the app reaches plugins (PLUGINS §7.5). The desktop's gateway
// is the single place the engine's `plugin.*` calls are made; the preview
// gives a fake one.

import type { JobView } from "../engine/rpc.gen";
import type { CapabilityName, JobPluginFields, PluginChangedEvent, PluginInvokeParams, PluginInvokeResult, PluginListResult, PluginLogsResult, PluginOptionsParams, PluginOptionsResult, PluginSettingsResult, PluginUiResult } from "./wire";

export interface PluginGateway {
  /** Whether the engine has plugins at all; when it does not, nothing of them is shown. */
  readonly isAvailable: boolean;
  list(): Promise<PluginListResult>;
  ui(id: string): Promise<PluginUiResult>;
  options(params: PluginOptionsParams): Promise<PluginOptionsResult>;
  invoke(params: PluginInvokeParams): Promise<PluginInvokeResult>;
  getSettings(id: string): Promise<PluginSettingsResult>;
  setSettings(id: string, values: Record<string, unknown>): Promise<void>;
  enable(id: string): Promise<void>;
  disable(id: string): Promise<void>;
  /** Removes it; `keepCredentials` keeps the secrets it saved. */
  uninstall(id: string, keepCredentials: boolean): Promise<void>;
  grant(id: string, capability: CapabilityName): Promise<void>;
  revoke(id: string, capability: CapabilityName): Promise<void>;
  update(id: string): Promise<void>;
  /** Installs a `.bwx` package from a path on this device. */
  install(path: string): Promise<void>;
  logs(id: string): Promise<PluginLogsResult>;
  /** Runs a scheduled task now. */
  run(id: string, task: string): Promise<void>;
  /** `job.answer`: answers a job paused with `input_required`. */
  answer(jobId: string, values: Record<string, unknown>): Promise<void>;
  /** What the job carries for plugins; empty while the engine reports none. */
  jobFields(job: JobView): JobPluginFields;
  /** Delivers `plugin.changed` from now on; returns a stop function. */
  listen(listener: (event: PluginChangedEvent) => void): () => void;
}
