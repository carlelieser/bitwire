// The independent truth the job list's window is held to: the preview's fake
// engine, read past the gate, for the params the model's own record stands
// for; and the fields of a job a row must show as the engine has them.

import type { JobListParams, JobView } from "../engine/rpc.gen";
import type { FakeEngine } from "../preview/engine";

export interface Truth {
  /** Every job the params match, in the engine's order; empty when nothing is listed. */
  ids: string[];
  /** Each id's index in `ids`. */
  index: Map<string, number>;
  /** Every job the engine holds, matching or not. */
  jobs: Map<string, JobView>;
}

/** The engine's whole list for `params`, in one read, and every job it holds. */
export async function truthOf(engine: FakeEngine, params: JobListParams | null): Promise<Truth> {
  const all = await engine.jobList({ limit: 1_000_000 });
  const jobs = new Map(all.jobs.map((each) => [each.id, each]));
  const ids = params === null ? [] : ((await engine.jobList({ ...params, fields: "ids", limit: 1_000_000 })).ids ?? []);
  return { ids, index: new Map(ids.map((id, at) => [id, at])), jobs };
}

/** What a row shows of its job that the engine stores: what the model holds every row to. */
export function shown(job: JobView): Record<string, unknown> {
  return { id: job.id, name: job.name, state: job.state, totalBytes: job.totalBytes, completedBytes: job.completedBytes, queue: job.queue, category: job.category, position: job.position };
}
