// What the settings window's buttons do beyond changing one setting.

import type { EngineApi } from "../engine/rpc.gen";
import { loadAll } from "../jobs/sync";
import type { ClientSettingsStore } from "./client";
import type { EngineSettingsStore, Outcome, SettingsKey } from "./engine";
import type { SectionId } from "./catalog";

/** The engine settings each section's **Restore defaults** resets. */
const SECTION_KEYS: Partial<Record<SectionId, SettingsKey[]>> = {
  general: ["storage.default_dir"],
  connections: ["connections.per_job", "connections.min_segment", "retry.max_attempts"],
  advanced: ["storage.preallocate"],
};

export interface Stores {
  engine: EngineSettingsStore;
  client: ClientSettingsStore;
}

/** Whether **Restore defaults** has anything to do in `section`. */
export function canRestore(section: SectionId): boolean {
  return section === "appearance" || SECTION_KEYS[section] !== undefined;
}

export async function restore(stores: Stores, section: SectionId): Outcome {
  if (section === "appearance") {
    stores.client.reset();
    return undefined;
  }
  return stores.engine.reset(SECTION_KEYS[section] ?? []);
}

/** The engine's first: if it refuses, nothing at all has changed. */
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

/** Takes finished downloads off the list, leaving their files; returns how many. */
export async function clearCompleted(api: EngineApi): Promise<number> {
  const result = await api.jobRemove({ filter: { state: "complete" } });
  return result.removed.length;
}

/** "1 completed download", "2 completed downloads". */
export function downloads(count: number, kind = ""): string {
  return `${count.toLocaleString()} ${kind}${count === 1 ? "download" : "downloads"}`;
}
