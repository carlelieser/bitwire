// The fake engine's `job.counts`: how many jobs there are in all, in each
// state, queue, and category, as the engine counts them: an entry only for
// a place with a job, states in a job's life order, queues and categories
// by id.

import type { CountsResult, GroupCount, JobState, JobView } from "../engine/rpc.gen";
import { STATE_RANK } from "./fakeSort";

function counted(ids: readonly string[]): GroupCount[] {
  const counts = new Map<string, number>();
  for (const id of ids) {
    counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  return [...counts].sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0)).map(([id, count]) => ({ id, count }));
}

export function jobCounts(jobs: readonly JobView[]): CountsResult {
  const states = counted(jobs.map((job) => job.state)).map(({ id, count }) => ({ state: id as JobState, count }));
  states.sort((left, right) => STATE_RANK[left.state] - STATE_RANK[right.state]);
  return { all: jobs.length, states, queues: counted(jobs.map((job) => job.queue)), categories: counted(jobs.map((job) => job.category)) };
}
