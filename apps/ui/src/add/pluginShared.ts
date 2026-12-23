// The add dialog's shared sections (PLUGINS §7.5 "The add dialog",
// "Sections"): one for each `batch` step of each call, since each
// `job.add` is a batch of its own, counting the rows of that call that run it.

import { type Accessor, createComputed, createMemo, createSignal, onCleanup, untrack } from "solid-js";

import type { Section } from "../plugins/addFields";
import { type Entry, isToAdd } from "./model";
import { type Batch, batchOf } from "./pluginRows";
import { forEachRowWhile, type RowReader } from "./rows";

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

/** How many rows of one call name one shared section, and the section as the last of them named it. */
interface Named {
  batch: Batch;
  section: Section;
  rows: number;
}

/**
 * The shared sections of each call, in call order, kept as rows change:
 * each row's shared sections are worked out when that row changes, and a
 * count by call and section moves by the difference. Within a call, sections
 * come in the order a row first named each since the dialog opened.
 */
export function createSharedIndex(rows: RowReader, isWanted: () => boolean, sharedOf: (entry: Entry) => readonly Section[]): Accessor<SharedSection[]> {
  const named = new Map<string, Named>();
  const [version, setVersion] = createSignal(0);
  const move = (sections: readonly Named[], step: 1 | -1) =>
    sections.forEach((each) => {
      const key = `${each.batch}\n${each.section.key}`;
      const before = named.get(key);
      named.set(key, { batch: each.batch, section: step > 0 ? each.section : (before?.section ?? each.section), rows: (before?.rows ?? 0) + step });
    });
  forEachRowWhile(rows, isWanted, (input) => {
    let share: readonly Named[] = [];
    const change = (next: readonly Named[]) => {
      move(share, -1);
      move(next, 1);
      share = next;
      setVersion((count) => count + 1);
    };
    createComputed(() => {
      const entry = rows.row(input);
      const next = entry === undefined || !isToAdd(entry) ? [] : sharedOf(entry).map((section) => ({ batch: batchOf(entry), section, rows: 1 }));
      const isSame = next.length === share.length && next.every((each, index) => each.batch === share[index]?.batch && each.section === share[index]?.section);
      untrack(() => isSame || change(next));
    });
    onCleanup(() => share.length === 0 || change([]));
  });
  return createMemo(() => {
    version();
    const listed = [...named.values()].filter((each) => each.rows > 0);
    const seen = new Set<string>();
    return BATCH_ORDER.flatMap((batch) => {
      const found = listed.filter((each) => each.batch === batch).map((each) => ({ ...each, isLater: seen.has(each.section.key) }));
      found.forEach((each) => seen.add(each.section.key));
      return found;
    });
  });
}
