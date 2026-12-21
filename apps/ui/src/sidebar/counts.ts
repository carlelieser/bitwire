// The live count beside each sidebar item.

import type { JobView } from "../engine/rpc.gen";
import { type ViewState, viewState } from "../jobs/format";
import { STATE_ORDER, type View } from "./views";

export interface Counts {
  all: number;
  states: Readonly<Record<ViewState, number>>;
  /** Jobs per queue id; a queue with no jobs is absent. */
  queues: ReadonlyMap<string, number>;
}

/** Every job counts once in All, once in its state, and once in its queue. */
export function countJobs(jobs: Iterable<JobView>): Counts {
  const states = Object.fromEntries(STATE_ORDER.map((state) => [state, 0])) as Record<ViewState, number>;
  const queues = new Map<string, number>();
  let all = 0;
  for (const job of jobs) {
    all += 1;
    states[viewState(job.state)] += 1;
    queues.set(job.queue, (queues.get(job.queue) ?? 0) + 1);
  }
  return { all, states, queues };
}

export function countOf(counts: Counts, view: View): number {
  switch (view.kind) {
    case "all":
      return counts.all;
    case "state":
      return counts.states[view.state];
    case "queue":
      return counts.queues.get(view.id) ?? 0;
  }
}

/** Lets a count memo stay quiet while the numbers are unchanged. */
export function sameCounts(left: Counts, right: Counts): boolean {
  const isSameQueues = left.queues.size === right.queues.size && [...left.queues].every(([id, count]) => right.queues.get(id) === count);
  return left.all === right.all && isSameQueues && STATE_ORDER.every((state) => left.states[state] === right.states[state]);
}
