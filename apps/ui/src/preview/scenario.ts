// The situations the preview can show, chosen by `?scenario=` in the address.

import type { FailureReason } from "../engine/transport";
import type { LeftOver } from "../settings/leftOver";
import { integrityJobs } from "./integrityJobs";
import { type SampleJobs, sampleJobs } from "./jobs";
import { manyJobs } from "./manyJobs";
import type { UpdateStatus } from "../update/status";
import { sampleQueues } from "./queues";
import type { UndoPlan } from "./fakeUndo";
import { sampleSettings, withInsecureHosts, withSidecarDiscovery } from "./settings";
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
  /** How often running downloads advance and report; the engine batches progress every 250 ms. */
  progressEveryMs: number;
  /** What a check for updates comes to. */
  updateResult: UpdateStatus;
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
  progressEveryMs: 1_000,
  updateResult: { kind: "upToDate" },
};

export const SCENARIOS = {
  all: EVERYTHING,
  empty: { ...EVERYTHING, description: "First run: no downloads, and none ever added.", jobs: () => ({ jobs: [], retrying: [], held: [] }), leftOver: null, hasHadJobs: false },
  integrity: {
    ...EVERYTHING,
    description: "Checksums in every state: unverified, verifying 63%, verified, mismatch, unsupported, weak, none; blocks that failed a Content-Digest; two downloads go on to verify. A digest ending in dead never matches.",
    jobs: integrityJobs,
  },
  "published-checksums": {
    ...EVERYTHING,
    description: "Checksum discovery is on: a link with `published` in it has a .sha256 file beside it, which the add dialog offers.",
    jobs: integrityJobs,
    settings: withSidecarDiscovery,
  },
  "empty-cleared": { ...EVERYTHING, description: "No downloads left after a cleared history.", jobs: () => ({ jobs: [], retrying: [], held: [] }), leftOver: null },
  "low-space": { ...EVERYTHING, description: "2 GB free: the add dialog warns for 4.7 GB (a link with `big`).", space: { kind: "free", freeBytes: 2 * GB } },
  "space-unreadable": { ...EVERYTHING, description: "The engine cannot read the volume's free space.", space: { kind: "unreadable" } },
  "undo-files-gone": { ...EVERYTHING, description: "Undo brings rows back, but the Trash was emptied of their files.", undo: "filesGone" },
  "undo-expired": { ...EVERYTHING, description: "Undo comes too late: the engine has made the removal final.", undo: "expired" },
  "many-jobs": { ...EVERYTHING, description: "10,000 downloads, 100 of them running and reporting progress every 250 ms: for measuring scrolling (`bitwirePreview.measureScroll`).", jobs: manyJobs, progressEveryMs: 250 },
  "engine-stops": { ...EVERYTHING, description: "The engine goes away after 3 s and never comes back.", connection: { kind: "drops", afterMs: 3_000 } },
  "engine-reconnects": { ...EVERYTHING, description: "The engine goes away after 3 s and answers the second reconnect.", connection: { kind: "drops", afterMs: 3_000, recoversOn: 2 } },
  "start-failed": { ...EVERYTHING, description: "The engine does not start.", connection: { kind: "refused", cause: "Another engine holds the data folder." } },
  "connection-refused": {
    ...EVERYTHING,
    description: "The engine refuses the shell's token, as the shell words it.",
    connection: { kind: "refused", cause: "The engine refused the connection: invalid token." },
  },
  "insecure-hosts-none": {
    ...EVERYTHING,
    description: "No host skips certificate checks.",
    settings: withInsecureHosts([], { layer: "default" }),
  },
  "insecure-hosts-file": {
    ...EVERYTHING,
    description: "config.toml lists the hosts that skip certificate checks.",
    settings: withInsecureHosts(["build.internal", "nas.local"], { layer: "file", origin: "/Users/preview/.config/bitwire/config.toml" }),
  },
  "insecure-hosts-variable": {
    ...EVERYTHING,
    description: "A variable lists the hosts that skip certificate checks, so the window cannot change them.",
    settings: withInsecureHosts(["10.0.0.2", "nas.local"], { layer: "environment", origin: "BITWIRE_TLS_INSECURE_HOSTS" }),
  },
  "start-failed-newer": {
    ...EVERYTHING,
    description: "The data is newer than this version; checking for updates finds one.",
    connection: { kind: "refused", cause: "This version is older than your data. Update Bitwire.", reason: "newerData" },
    updateResult: { kind: "ready", version: "0.2.0" },
  },
  "start-failed-config": {
    ...EVERYTHING,
    description: "The engine refuses an invalid config.toml.",
    connection: { kind: "refused", cause: "config.toml line 4: unknown key.", reason: "invalidConfiguration" },
  },
} satisfies Record<string, Scenario>;

export type ScenarioName = keyof typeof SCENARIOS;

export const SCENARIO_NAMES = Object.keys(SCENARIOS) as ScenarioName[];
