// What the settings window's buttons do beyond changing one setting.

import type { EngineApi } from "../engine/rpc.gen";
import { reasonOf, withoutStop } from "../engine/errors";
import { sentence, type Words } from "../i18n";
import { toasts, type ToastQueue } from "../components/toasts";
import { loadAll } from "../jobs/sync";
import { removedToast } from "../jobs/undo";
import type { Shell } from "../shell";
import type { ClientSettings, ClientSettingsStore } from "./client";
import type { EngineSettingsStore, Outcome, SettingsKey } from "./engine";
import type { SectionId } from "./catalog";

/** The engine settings each section's **Restore defaults** resets. */
const SECTION_KEYS: Partial<Record<SectionId, SettingsKey[]>> = {
  general: ["storage.default_dir", "storage.sort_by_category", "clipboard.enabled", "clipboard.extensions", "update.check", "update.channel"],
  downloads: ["storage.conflict", "checksum.sidecar_discovery", "history.retention"],
  categories: ["categories.builtin", "categories.user"],
  connections: [
    "connections.per_job",
    "connections.per_host",
    "connections.global",
    "connections.min_segment",
    "connections.read_timeout",
    "connections.stall_after",
    "retry.max_attempts",
    "retry.max_after",
  ],
  limits: ["limits.download", "limits.presets"],
  proxies: ["proxy.mode", "proxy.manual.type", "proxy.manual.host", "proxy.manual.port", "proxy.remote_dns", "proxy.bypass"],
  advanced: ["storage.preallocate", "resume.on_remote_change", "tls.insecure_hosts", "engine.idle_exit"],
};

/** And the settings this app keeps itself. */
const CLIENT_KEYS: Partial<Record<SectionId, (keyof ClientSettings)[]>> = {
  general: ["showSpeed", "alwaysInDock", "skipAddDialog"],
  appearance: ["theme", "density"],
  notifications: ["notifyFinished", "notifyFailed", "notifyAdded", "notifyClipboard"],
};

export interface Stores {
  engine: EngineSettingsStore;
  client: ClientSettingsStore;
}

/** Whether **Restore defaults** has anything to do in `section`. */
export function canRestore(section: SectionId): boolean {
  return SECTION_KEYS[section] !== undefined || CLIENT_KEYS[section] !== undefined;
}

/** The engine's first: if it refuses, nothing at all has changed. What the policy locks stays as it sets it. */
export async function restore(stores: Stores, section: SectionId): Outcome {
  const engineKeys = SECTION_KEYS[section]?.filter((key) => !stores.engine.isPolicyLocked(key));
  const refusal = engineKeys === undefined ? undefined : await stores.engine.reset(engineKeys);
  if (refusal === undefined) {
    stores.client.reset(CLIENT_KEYS[section] ?? []);
  }
  return refusal;
}

/** In the same order as `restore`. */
export async function resetAll(stores: Stores): Outcome {
  const refusal = await stores.engine.reset();
  if (refusal === undefined) {
    stores.client.reset();
  }
  return refusal;
}

export async function countCompleted(api: EngineApi): Promise<number> {
  const jobs = await loadAll(api);
  return jobs.filter((job) => job.state === "complete").length;
}

/** Takes finished downloads off the list, leaving their files; a toast says how many, with **Undo**. */
export async function clearCompleted(api: EngineApi, queue: ToastQueue = toasts): Promise<number> {
  const result = await api.jobRemove({ filter: { state: "complete" } });
  const removed = result.removedCount ?? 0;
  queue.show(removedToast(api, `Cleared ${downloads(removed)}.`, result.undo, queue));
  return removed;
}

/** "1 completed download", "2 completed downloads". */
export function downloads(count: number, kind = ""): string {
  return `${count.toLocaleString()} ${kind}${count === 1 ? "download" : "downloads"}`;
}

/** Why the data folder could not be shown; `undefined` when it was. */
export async function revealDataFolder(shell: Pick<Shell, "revealDataFolder">): Promise<string | undefined> {
  try {
    await shell.revealDataFolder();
    return undefined;
  } catch (error) {
    return reasonOf(error);
  }
}

/** Why the welcome flow could not be run again; `undefined` when the shell took the request. */
export async function runSetupAgain(shell: Pick<Shell, "runSetupAgain">): Promise<Words | undefined> {
  try {
    await shell.runSetupAgain?.();
    return undefined;
  } catch (error) {
    return sentence("settings-run-setup-failed", { reason: withoutStop(reasonOf(error)) });
  }
}
