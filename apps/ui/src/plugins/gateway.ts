// The one way the app reaches plugins (PLUGINS §7.5). The desktop's gateway
// is the single place the engine's `plugin.*` calls are made; the preview
// gives a fake one.

import type { JobView, ProbeResult } from "../engine/rpc.gen";
import type { PluginPart } from "./parts";
import type { CapabilityName, JobPluginFields, PluginChangedEvent, PluginInspectResult, PluginInvokeParams, PluginInvokeResult, PluginListResult, PluginLogsResult, PluginOptionsParams, PluginOptionsResult, PlanStepsParams, PlanStepsResult, PluginSettingsResult, PluginUiResult, ProbePluginFields } from "./wire";

export interface PluginGateway {
  /** Whether the engine has plugins at all; when it does not, nothing of them is shown. */
  readonly isAvailable: boolean;
  /** Whether the engine serves every method `part` needs; a part it does not is not rendered. */
  has(part: PluginPart): boolean;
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
  /** Updates to `version`, the one the person reviewed; the engine refuses it when another is on offer. */
  update(id: string, version: string): Promise<void>;
  /** Reads a `.bwx` package on this device for the install review; installs nothing. */
  inspect(path: string): Promise<PluginInspectResult>;
  /** Installs the package at `path` the person reviewed: the engine refuses it when its hash is no longer `packageHash`. */
  install(path: string, packageHash: string): Promise<void>;
  logs(id: string): Promise<PluginLogsResult>;
  /** Runs a scheduled task now. */
  run(id: string, task: string): Promise<void>;
  /** `job.answer`: answers a job paused with `input_required`. */
  answer(jobId: string, values: Record<string, unknown>): Promise<void>;
  /** What the job carries for plugins; empty while the engine reports none. */
  jobFields(job: JobView): JobPluginFields;
  /** What a `job.probe` answer says of plugins; empty while the engine reports none. */
  probeFields(probe: ProbeResult): ProbePluginFields;
  /** `job.planSteps`: the plugin steps the rules would give each row of an add (ARCHITECTURE §9.2). */
  planSteps(params: PlanStepsParams): Promise<PlanStepsResult>;
  /** Delivers `plugin.changed` from now on; returns a stop function. */
  listen(listener: (event: PluginChangedEvent) => void): () => void;
}
