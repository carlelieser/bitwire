import type { DiagnosticsResult, JobView, PluginView } from "../engine/rpc.gen";
import { jobCounts } from "./fakeCounts";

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
    plugins: plugins.map(({ id, version, status }) => ({ id, version, isEnabled: status === "enabled", faultsLast24Hours: 0 })),
    warnings: [],
    warningsDropped: 0,
  };
}
