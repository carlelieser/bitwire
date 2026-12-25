// The fake engine's `engine.diagnostics`: its version, its jobs counted by
// state and its queues and categories counted, and its plugins by id, with
// no setting changed and no warning.

import type { DiagnosticsResult, JobView, PluginView } from "../engine/rpc.gen";
import { jobCounts } from "./fakeCounts";

/** What the preview's engine reports of itself, as the engine reports it. */
export interface DiagnosedEngine {
  version: string;
  jobs: readonly JobView[];
  queues: number;
  categories: number;
  plugins: readonly PluginView[];
}

export function diagnosticsOf(engine: DiagnosedEngine): DiagnosticsResult {
  const plugins = [...engine.plugins].sort((left, right) => (left.id < right.id ? -1 : left.id > right.id ? 1 : 0));
  return {
    engine: { version: engine.version, schemaVersion: 1, uptimeSeconds: 0 },
    counts: { byState: jobCounts(engine.jobs).states, queues: engine.queues, categories: engine.categories },
    changedSettings: [],
    plugins: plugins.map(({ id, version, status }) => ({ id, version, isEnabled: status === "enabled" })),
    warnings: [],
    warningsDropped: 0,
  };
}
