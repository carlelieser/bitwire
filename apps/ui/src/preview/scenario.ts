// The situations the preview can show, chosen by `?scenario=` in the address.

import type { FailureReason } from "../engine/transport";
import type { LeftOver } from "../settings/leftOver";
import { type SampleJobs, sampleJobs } from "./jobs";
import { sampleQueues } from "./queues";
import type { UndoPlan } from "./fakeUndo";
import { sampleSettings } from "./settings";
import type { QueueView, SettingsView } from "../engine/rpc.gen";

const GB = 1_000_000_000;

/** How the engine connection behaves. */
export type ConnectionPlan =
  | { kind: "up" }
  /** Goes away after `afterMs`; comes back on reconnect attempt `recoversOn` (1 is the first), or never. */
  | { kind: "drops"; afterMs: number; recoversOn?: number }
  | { kind: "refused"; cause: string; reason?: FailureReason };

export type SpacePlan = { kind: "free"; freeBytes: number } | { kind: "unreadable" };

export interface Scenario {
  description: string;
  jobs: (now: number) => SampleJobs;
  queues: () => QueueView[];
  settings: () => SettingsView;
  leftOver: LeftOver | null;
  space: SpacePlan;
  connection: ConnectionPlan;
  /** The engine has had a download before, even when none is left. */
  hasHadJobs: boolean;
  undo: UndoPlan;
}

const LEFT_OVER: LeftOver = { found: "/Users/preview/Library/Application Support/Bitwire/config.toml", readFrom: "/Users/preview/.config/bitwire/config.toml" };

const EVERYTHING: Scenario = {
  description: "Every state, queues, settings from each layer, a left-over config, plenty of room.",
  jobs: sampleJobs,
  queues: sampleQueues,
  settings: sampleSettings,
  leftOver: LEFT_OVER,
  space: { kind: "free", freeBytes: 200 * GB },
  connection: { kind: "up" },
  hasHadJobs: true,
  undo: "restores",
};

export const SCENARIOS = {
  all: EVERYTHING,
  empty: { ...EVERYTHING, description: "First run: no downloads, and none ever added.", jobs: () => ({ jobs: [], retrying: [] }), leftOver: null, hasHadJobs: false },
  "empty-cleared": { ...EVERYTHING, description: "No downloads left after a cleared history.", jobs: () => ({ jobs: [], retrying: [] }), leftOver: null },
  "low-space": { ...EVERYTHING, description: "2 GB free: the add dialog warns for 4.7 GB (a link with `big`).", space: { kind: "free", freeBytes: 2 * GB } },
  "space-unreadable": { ...EVERYTHING, description: "The engine cannot read the volume's free space.", space: { kind: "unreadable" } },
  "undo-keeps-files": { ...EVERYTHING, description: "Undo brings rows back but their files stay in the Trash, as on macOS.", undo: "keepsFiles" },
  "undo-expired": { ...EVERYTHING, description: "Undo comes too late: the engine has made the removal final.", undo: "expired" },
  "engine-stops": { ...EVERYTHING, description: "The engine goes away after 3 s and never comes back.", connection: { kind: "drops", afterMs: 3_000 } },
  "engine-reconnects": { ...EVERYTHING, description: "The engine goes away after 3 s and answers the second reconnect.", connection: { kind: "drops", afterMs: 3_000, recoversOn: 2 } },
  "start-failed": { ...EVERYTHING, description: "The engine does not start.", connection: { kind: "refused", cause: "Another engine holds the data folder." } },
  "start-failed-config": {
    ...EVERYTHING,
    description: "The engine refuses an invalid config.toml.",
    connection: { kind: "refused", cause: "config.toml line 4: unknown key.", reason: "invalidConfiguration" },
  },
} satisfies Record<string, Scenario>;

export type ScenarioName = keyof typeof SCENARIOS;

export const SCENARIO_NAMES = Object.keys(SCENARIOS) as ScenarioName[];
