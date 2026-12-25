// The two scenarios most others start from (`scenario.ts` lists them all).

import type { LeftOver } from "../settings/leftOver";
import { sampleJobs } from "./jobs";
import { sampleQueues } from "./queues";
import type { Scenario } from "./scenarioTypes";
import { sampleSettings } from "./settings";
import { firstRunSettings } from "./welcomeSettings";

export const GB = 1_000_000_000;

const LEFT_OVER: LeftOver = { found: "/Users/preview/Library/Application Support/Bitwire/config.toml", readFrom: "/Users/preview/.config/bitwire/config.toml" };

export const EVERYTHING: Scenario = {
  description: "Every state, queues, settings from each layer, a left-over config, plenty of room.",
  jobs: sampleJobs,
  queues: sampleQueues,
  settings: sampleSettings,
  leftOver: LEFT_OVER,
  space: { kind: "free", freeBytes: 200 * GB },
  connection: { kind: "up" },
  hasHadJobs: true,
  undo: "restores",
  progressEveryMs: 1_000,
  updateResult: { kind: "upToDate" },
  desktop: { clipboardAccess: "allowed", permission: "granted" },
};

/** The welcome flow over a data folder nobody has set up. */
export const FIRST_RUN: Scenario = {
  ...EVERYTHING,
  description: "First run: the welcome flow over a data folder nobody has set up, every setting at its default. Step 2 refuses a folder with `missing` or `read-only` in its path, as the engine does for one that is not there or not writable. Finishing lands on All with its first-run empty state.",
  jobs: () => ({ jobs: [], retrying: [], held: [] }),
  settings: firstRunSettings,
  leftOver: null,
  hasHadJobs: false,
};
