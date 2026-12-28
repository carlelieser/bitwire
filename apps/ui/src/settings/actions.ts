import type { EngineApi } from "../engine/rpc.gen";
import { reasonOf, withoutStop } from "../engine/errors";
import { message, sentence, type Words } from "../i18n";
import { toasts, type ToastQueue } from "../components/toasts";
import { loadAll } from "../jobs/sync";
import { removedToast } from "../jobs/undo";
import type { Shell } from "../shell";
import type { ClientSettings, ClientSettingsStore } from "./client";
import type { EngineSettingsStore, Outcome, SettingsKey } from "./engine";
import type { SectionId } from "./catalog";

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

const CLIENT_KEYS: Partial<Record<SectionId, (keyof ClientSettings)[]>> = {
  general: ["showSpeed", "alwaysInDock", "skipAddDialog"],
  appearance: ["theme", "density"],
  notifications: ["notifyFinished", "notifyFailed", "notifyAdded", "notifyClipboard"],
};

export interface Stores {
  engine: EngineSettingsStore;
  client: ClientSettingsStore;
}

export function canRestore(section: SectionId): boolean {
  return SECTION_KEYS[section] !== undefined || CLIENT_KEYS[section] !== undefined;
}

/** The engine goes first so that a refusal leaves nothing changed. Policy-locked keys are skipped. */
export async function restore(stores: Stores, section: SectionId): Outcome {
  const engineKeys = SECTION_KEYS[section]?.filter((key) => !stores.engine.isPolicyLocked(key));
  const refusal = engineKeys === undefined ? undefined : await stores.engine.reset(engineKeys);
  if (refusal === undefined) {
    stores.client.reset(CLIENT_KEYS[section] ?? []);
  }
  return refusal;
}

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

export async function clearCompleted(api: EngineApi, queue: ToastQueue = toasts): Promise<number> {
  const result = await api.jobRemove({ filter: { state: "complete" } });
  const removed = result.removedCount ?? 0;
  queue.show(removedToast(api, message("settings-cleared", { downloads: downloads(removed) }), result.undo, queue));
  return removed;
}

export function downloads(count: number, kind = ""): string {
  return kind === "" ? message("settings-download-count-plain", { count }) : message("settings-download-count", { count, kind });
}

export async function revealDataFolder(shell: Pick<Shell, "revealDataFolder">): Promise<string | undefined> {
  try {
    await shell.revealDataFolder();
    return undefined;
  } catch (error) {
    return reasonOf(error);
  }
}

export async function runSetupAgain(shell: Pick<Shell, "runSetupAgain">): Promise<Words | undefined> {
  try {
    await shell.runSetupAgain?.();
    return undefined;
  } catch (error) {
    return sentence("settings-run-setup-failed", { reason: withoutStop(reasonOf(error)) });
  }
}
