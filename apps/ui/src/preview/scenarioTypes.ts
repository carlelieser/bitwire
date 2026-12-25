// What a preview scenario says of the engine and the system it shows
// (`scenario.ts` lists them).

import type { QueueView, SettingsView } from "../engine/rpc.gen";
import type { FailureReason, KeepsStopping } from "../engine/transport";
import type { LeftOver } from "../settings/leftOver";
import type { UpdateStatus } from "../update/status";
import type { FailedReads } from "./failedReads";
import type { DesktopPlan } from "./fakeDesktop";
import type { ClockWatch } from "./fakeHistory";
import type { Listing } from "./fakeListing";
import type { UndoPlan } from "./fakeUndo";
import type { SampleJobs } from "./jobs";

/** How the engine connection behaves. */
export type ConnectionPlan =
  /** `stopFails`: Restart engine's stop fails, so the engine and its session are kept. `restartRefused`: Restart engine's start is refused so, which is Start failed. */
  | { kind: "up"; stopFails?: boolean; restartRefused?: StartRefusal }
  /** Goes away after `afterMs`; comes back on reconnect attempt `recoversOn` (1 is the first), or never. */
  | { kind: "drops"; afterMs: number; recoversOn?: number; holdsChanges?: boolean; answersFirst?: number }
  /** `startsOn`: the start, restarts counted from 1, that the engine makes, and every one after; none when absent. `startedElsewhere`: another window's start makes it just before **Start with default settings** is pressed here (#462). */
  | ({ kind: "refused"; startsOn?: number; startedElsewhere?: boolean } & StartRefusal);

/** Why the engine refused to start, as the shell tells it; and for an engine that keeps stopping, how its last session ended. */
export interface StartRefusal extends KeepsStopping {
  cause: string;
  reason?: FailureReason;
}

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
  /** What the system lets Bitwire do with the clipboard and with notifications. */
  desktop: DesktopPlan;
  /** Categories the settings still list but the engine no longer knows, as after another window removed them: a job given one is refused. */
  retiredCategories?: readonly string[];
  /** The engine has plugins: the preview's fake ones (`pluginList.ts`); without, none, as the engine has today. */
  hasPlugins?: boolean;
  /** The plugin methods the engine lists in `api.hello` (`pluginMethods.ts`); main's when absent. */
  pluginMethods?: readonly string[];
  /** The settings window reaches the plugins through the engine's `plugin.*` methods and the real gateway, over the preview's plugins. */
  hasEnginePlugins?: boolean;
  /** What the add dialog starts with when the address gives no `text`. */
  addText?: () => string;
  /** How long the engine takes to answer a probe; at once when absent. */
  probeMs?: number;
  /** How long the engine takes to answer a settings change; at once when absent. */
  settingsMs?: number;
  /** How much a command's answer lists; the engine's own when absent. */
  listing?: Listing;
  /** The engine watches a wall clock it does not believe yet, so what a count of days would remove is partly still to come. */
  clockWatch?: ClockWatch;
  /** The first this many reads of each thing the main window loads fail, as an engine that is not ready does. */
  failedReads?: FailedReads;
  /** How `job.checkDuplicates` goes wrong: refused (for the first `first` calls, or every call when absent), or as if the engine were away. */
  duplicateCheck?: { kind: "refused"; first?: number } | { kind: "away" };
}
