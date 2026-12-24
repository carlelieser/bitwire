// The live count beside each sidebar item.

import type { CountsResult, GroupCount } from "../engine/rpc.gen";
import { type ViewState, viewState } from "../jobs/format";
import { STATE_ORDER, type View } from "./views";

export interface Counts {
  all: number;
  states: Readonly<Record<ViewState, number>>;
  /** Jobs per queue id; a queue with no jobs is absent. */
  queues: ReadonlyMap<string, number>;
  /** Jobs per category id; a category with no jobs is absent. */
  categories: ReadonlyMap<string, number>;
}

/** The engine's `job.counts` (ARCHITECTURE §9.2), its states folded into the sidebar's groups. */
export function countsFromResult(result: CountsResult): Counts {
  const states = Object.fromEntries(STATE_ORDER.map((state) => [state, 0])) as Record<ViewState, number>;
  for (const { state, count } of result.states) {
    states[viewState(state)] += count;
  }
  const byId = (groups: readonly GroupCount[]) => new Map(groups.map(({ id, count }) => [id, count]));
  return { all: result.all, states, queues: byId(result.queues), categories: byId(result.categories) };
}

export function countOf(counts: Counts, view: View): number {
  switch (view.kind) {
    case "all":
      return counts.all;
    case "state":
      return counts.states[view.state];
    case "queue":
      return counts.queues.get(view.id) ?? 0;
    case "category":
      return counts.categories.get(view.id) ?? 0;
  }
}

function sameMap(left: ReadonlyMap<string, number>, right: ReadonlyMap<string, number>): boolean {
  return left.size === right.size && [...left].every(([id, count]) => right.get(id) === count);
}

/** Lets a count memo stay quiet while the numbers are unchanged. */
export function sameCounts(left: Counts, right: Counts): boolean {
  const isSameGroups = sameMap(left.queues, right.queues) && sameMap(left.categories, right.categories);
  return left.all === right.all && isSameGroups && STATE_ORDER.every((state) => left.states[state] === right.states[state]);
}
