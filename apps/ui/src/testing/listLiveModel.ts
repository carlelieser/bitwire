// What a sort by a live value must show, by FEATURES §5 "Sorting and order"
// worked out here: when the header is clicked, the rows the window holds
// are ordered by the values they show then, ties keeping their order and a
// missing value last, and the other ids follow as read. After that no row
// moves: a job that leaves the list leaves, one that comes to match goes
// first, and pages read later come after, in the order the list is read in.

import { expect } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import type { Sort } from "../jobs/tableOrder";
import type { Truth } from "./listTruth";

/** What the window shows of a row that only it knows: the live values from its progress events. */
export interface LiveValues {
  speed: number;
  connections: number;
}

type Key = (job: JobView, live: LiveValues) => number | undefined;

const KEYS: Readonly<Record<string, Key>> = {
  progress: (job) => (job.totalBytes === undefined || job.totalBytes === 0 ? undefined : Math.min(100, Math.floor((job.completedBytes / job.totalBytes) * 100))),
  speed: (_, live) => live.speed,
  eta: (job, live) => (job.totalBytes === undefined || live.speed <= 0 ? undefined : Math.max(0, job.totalBytes - job.completedBytes) / live.speed),
  connections: (_, live) => live.connections,
};

/** The ids of `held` ordered by `sort`, each valued by its job as the engine has it and its live values as the window shows them. */
export function liveSorted(held: readonly string[], sort: Sort, value: { job: (id: string) => JobView; live: (id: string) => LiveValues }): string[] {
  const key = KEYS[sort.key] as Key;
  const sign = sort.direction === "ascending" ? 1 : -1;
  const keyed = held.map((id, at) => ({ id, at, key: key(value.job(id), value.live(id)) }));
  keyed.sort((left, right) => {
    if (left.key === undefined || right.key === undefined) {
      const missing = (left.key === undefined ? 1 : 0) - (right.key === undefined ? 1 : 0);
      return missing === 0 ? left.at - right.at : missing;
    }
    return sign * (left.key - right.key) || left.at - right.at;
  });
  return keyed.map((each) => each.id);
}

/** What a live sort's order is held to: the order it left, `before`; the jobs that may sort anywhere, `unplaced`; and those changed since, `changed`. */
export interface LiveHold {
  before: readonly string[];
  unplaced: ReadonlySet<string>;
  changed: ReadonlySet<string>;
}

/**
 * Holds `listed`, the ids the window lists now (marked rows left out), to
 * the order the live sort left, `before`: the jobs still listed keep their
 * order; jobs new to the list are either first, in the engine's order, and
 * only jobs a change made match, or after, as pages read them, in the
 * engine's order; and nothing the window has read up to the last of them is
 * missing. Jobs `unplaced` are left out of the engine's order and of finding
 * the last row read: a job that changed may now sort anywhere, its row
 * staying, and a selected one waits where it was for its page.
 */
export function expectLiveOrder(listed: readonly string[], truth: Truth, hold: LiveHold): void {
  const { before, unplaced, changed } = hold;
  const kept = before.filter((id) => truth.index.has(id));
  const keptSet = new Set(kept);
  const start = listed.findIndex((id) => keptSet.has(id));
  const first = start < 0 ? [] : listed.slice(0, start);
  const after = start < 0 ? listed : listed.slice(start + kept.length);
  expect(start < 0 ? [] : listed.slice(start, start + kept.length), "the rows a live sort ordered stay in its order").toEqual(kept);
  const byEngine = (ids: readonly string[]) => [...ids].sort((left, right) => (truth.index.get(left) ?? -1) - (truth.index.get(right) ?? -1));
  const placed = (ids: readonly string[]) => ids.filter((id) => !unplaced.has(id));
  expect(placed(first), "jobs that came to match go first, in the engine's order").toEqual(byEngine(placed(first)));
  expect(first.filter((id) => !changed.has(id)), "only jobs a change made match come first").toEqual([]);
  expect(placed(after), "rows read after a live sort come in the order the list is read in").toEqual(byEngine(placed(after)));
  expect(listed.filter((id) => !truth.index.has(id)), "every row listed is one the engine lists").toEqual([]);
  const frontier = Math.max(-1, ...listed.filter((id) => !unplaced.has(id)).map((id) => truth.index.get(id) as number));
  const isListed = new Set(listed);
  expect(truth.ids.slice(0, frontier + 1).filter((id) => !isListed.has(id)), "nothing the engine lists up to the last row read is missing").toEqual([]);
}
