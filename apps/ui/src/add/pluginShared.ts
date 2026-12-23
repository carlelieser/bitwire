// The add dialog's shared sections (PLUGINS §7.5 "The add dialog",
// "Sections"): one for each `batch` step of each call, since each
// `job.add` is a batch of its own, counting the rows of that call that run it.

import type { Section } from "../plugins/addFields";
import type { Entry } from "./model";
import { type Batch, batchOf } from "./pluginRows";

/** The calls in the order the dialog sends them. */
export const BATCH_ORDER: readonly Batch[] = ["skip", "replace", "add"];

export interface SharedSection {
  batch: Batch;
  section: Section;
  /** The rows of the call whose plan holds the step. */
  rows: number;
  /** Whether an earlier call runs the same step, so this one names whose rows it applies to. */
  isLater: boolean;
}

/** The shared sections of each call, in call order and, within one, in the order rows name them. */
export function sharedSections(rows: readonly Entry[], sharedOf: (entry: Entry) => readonly Section[]): SharedSection[] {
  const found: SharedSection[] = [];
  const seen = new Set<string>();
  for (const batch of BATCH_ORDER) {
    const counts = new Map<string, { section: Section; rows: number }>();
    for (const section of rows.filter((entry) => batchOf(entry) === batch).flatMap(sharedOf)) {
      const count = counts.get(section.key);
      counts.set(section.key, { section: count?.section ?? section, rows: (count?.rows ?? 0) + 1 });
    }
    found.push(...[...counts.values()].map((each) => ({ batch, ...each, isLater: seen.has(each.section.key) })));
    counts.forEach((_, key) => seen.add(key));
  }
  return found;
}
