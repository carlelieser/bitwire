// Which plugin sections each row of the add dialog shows (PLUGINS §7.5 "The
// add dialog"), worked out once for each row's probe answer, plan, and the
// plugin list, so a probe answer for one row costs no work for the others,
// and none at all while the engine has no plugins.

import { createMemo } from "solid-js";

import { NO_ROW_PLUGINS, pluginsById, type RowPlugins, rowSections } from "../plugins/addFields";
import type { Plugins } from "../plugins/context";
import type { PluginEntry } from "../plugins/contributions";
import type { PlannedStep, ProbePluginFields } from "../plugins/wire";
import type { DuplicateChoice, Entry } from "./model";

/** Which `job.add` a row goes in: one call, so one batch, for each way of treating a duplicate. */
export type Batch = DuplicateChoice;

export const batchOf = (entry: Entry): Batch => entry.duplicate?.choice ?? "skip";

export function probeOf(entry: Entry) {
  return entry.status.kind === "ready" || entry.status.kind === "refused" ? entry.status.probe : undefined;
}

interface Worked {
  probe: ReturnType<typeof probeOf>;
  steps: readonly PlannedStep[];
  list: ReadonlyMap<string, PluginEntry>;
  found: RowPlugins;
}

export interface RowPluginsDeps {
  plugins: Pick<Plugins, "gateway" | "view" | "entries">;
  stepsOf: (input: string) => readonly PlannedStep[];
}

export function createRowPlugins(deps: RowPluginsDeps) {
  const list = createMemo(() => pluginsById(deps.plugins.entries()));
  const isListLoading = () => deps.plugins.view().kind === "loading";
  /** Whether the engine has plugins at all, or may still say so. */
  const hasPlugins = () => list().size > 0 || isListLoading();
  const worked = new Map<string, Worked>();
  const work = (probe: Worked["probe"], steps: readonly PlannedStep[], byId: Worked["list"]): RowPlugins => {
    const named: ProbePluginFields = probe === undefined ? {} : deps.plugins.gateway.probeFields(probe);
    const found = rowSections(byId, named, steps);
    return isListLoading() && named.plugin !== undefined ? { ...found, loading: [named.plugin.id] } : found;
  };
  /** The row's sections and the plugins it names but can't show. */
  const of = (entry: Entry): RowPlugins => {
    if (!hasPlugins()) {
      return NO_ROW_PLUGINS;
    }
    const probe = probeOf(entry);
    const steps = deps.stepsOf(entry.input);
    const byId = list();
    const before = worked.get(entry.input);
    if (entry.status.kind === "checking" && before !== undefined) {
      return before.found;
    }
    const isSame = before !== undefined && before.probe === probe && before.steps === steps;
    if (isSame && before.list === byId) {
      return before.found;
    }
    const found = work(probe, steps, byId);
    worked.set(entry.input, { probe, steps, list: byId, found });
    return found;
  };
  /** Forgets rows whose links left the list. */
  const forget = (kept: (input: string) => boolean) => [...worked.keys()].filter((input) => !kept(input)).forEach((input) => worked.delete(input));
  return { of, hasPlugins, forget };
}

export type RowPluginsState = ReturnType<typeof createRowPlugins>;
