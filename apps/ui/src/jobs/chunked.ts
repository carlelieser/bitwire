// Commands on more jobs than one engine call takes (ARCHITECTURE §9.2):
// the ids go in calls of at most `MAX_COMMAND_IDS`, one after another, and
// the results add up to one, so the person sees one toast and one Undo.

import { isOutcomeUnknown } from "../engine/errors";
import type { EngineApi, JobRemoveParams, JobsResult, RemoveResult, SkippedJob } from "../engine/rpc.gen";
import type { Skips } from "./skipped";

/** The most ids one engine call takes: `bw_core::api::select::MAX_COMMAND_IDS`, which the schema states only in prose (ARCHITECTURE §9.2). */
export const MAX_COMMAND_IDS = 250_000;

/** The most entries a result lists of each kind, and the most ids beside them; counts say how many in all. */
const LISTED = 1_000;
const LISTED_IDS = 100_000;

/** The first ids of two results, in order. */
function mergedIds(left: { ids?: string[] }, right: { ids?: string[] }): string[] {
  return [...(left.ids ?? []), ...(right.ids ?? [])].slice(0, LISTED_IDS);
}

/** `ids` in runs of at most `size`, in order. */
export function chunks<T>(ids: readonly T[], size: number = MAX_COMMAND_IDS): T[][] {
  const runs: T[][] = [];
  for (let start = 0; start < ids.length; start += size) {
    runs.push(ids.slice(start, start + size));
  }
  return runs;
}

/** The skips of two results as one. */
function mergedSkips(left: Skips, right: Skips): Skips {
  const skipped = [...(left.skipped ?? []), ...(right.skipped ?? [])].slice(0, LISTED);
  return { skippedCount: (left.skippedCount ?? 0) + (right.skippedCount ?? 0), ...(skipped.length === 0 ? {} : { skipped }) };
}

/** `ids` the engine never got to, after a later call failed: each counts as skipped, as the engine counts the ids after a failed batch. */
function unreached(ids: readonly string[]): Skips {
  const skipped = ids.slice(0, LISTED).map((id): SkippedJob => ({ id, reason: "failed" }));
  return { skippedCount: ids.length, skipped };
}

function mergedJobs(left: JobsResult, right: JobsResult): JobsResult {
  const changedCount = (left.changedCount ?? left.jobs.length) + (right.changedCount ?? right.jobs.length);
  return { jobs: [...left.jobs, ...right.jobs].slice(0, LISTED), changedCount, ids: mergedIds(left, right), ...mergedSkips(left, right) };
}

/** The run of a long action whose connection closed before the engine answered (P-122): its outcome is unknown, and the runs after it were never sent. */
export interface Lost {
  error: unknown;
  ids: readonly string[];
  unsent: number;
}

/** A long action whose first run was lost: nothing was done for certain. */
export class LostRun extends Error {
  readonly lost: Lost;

  constructor(lost: Lost) {
    // No message: it is never shown; `failedActionToast` words it.
    super();
    this.name = "LostRun";
    this.lost = lost;
  }
}

/** The results of the runs that were answered, and the run lost after them, if one was. */
export type Sent<Result> = Result & { lost?: Lost };

/** The first run's failure is the action's: a lost one as a [`LostRun`] when runs came after it. */
async function first<Result>(runs: readonly string[][], call: (ids: string[]) => Promise<Result>): Promise<Result> {
  try {
    return await call(runs[0] ?? []);
  } catch (error) {
    throw runs.length > 1 && isOutcomeUnknown(error) ? new LostRun({ error, ids: runs[0] ?? [], unsent: runs.slice(1).flat().length }) : error;
  }
}

/** After a later run failed: a lost one is told as lost, its ids not counted; another leaves its ids and the rest skipped. */
function stopped<Result extends Skips>(result: Result, runs: readonly string[][], index: number, error: unknown): Sent<Result> {
  if (isOutcomeUnknown(error)) {
    return { ...result, lost: { error, ids: runs[index] ?? [], unsent: runs.slice(index + 1).flat().length } };
  }
  return { ...result, ...mergedSkips(result, unreached(runs.slice(index).flat())) };
}

/** Sends `call` for each run of `ids`. The first call's failure is the command's; a later one's leaves its ids and the rest skipped. */
export function sendChunked(ids: readonly string[], call: (ids: string[]) => Promise<JobsResult>): Promise<Sent<JobsResult>> {
  return sendRuns(chunks(ids), call);
}

/** Sends `call` for each of `runs`, in order, as `sendChunked` does. */
export async function sendRuns(runs: readonly string[][], call: (ids: string[]) => Promise<JobsResult>): Promise<Sent<JobsResult>> {
  let result = await first(runs, call);
  for (const [index, run] of runs.entries()) {
    if (index === 0) {
      continue;
    }
    try {
      result = mergedJobs(result, await call(run));
    } catch (error) {
      return stopped(result, runs, index, error);
    }
  }
  return result;
}

function mergedRemovals(left: RemoveResult, right: RemoveResult): RemoveResult {
  const removedCount = (left.removedCount ?? 0) + (right.removedCount ?? 0);
  const dataKept = [...(left.dataKept ?? []), ...(right.dataKept ?? [])].slice(0, LISTED);
  const undo = right.undo ?? left.undo;
  return {
    removedCount,
    ids: mergedIds(left, right),
    trashedCount: (left.trashedCount ?? 0) + (right.trashedCount ?? 0),
    dataKeptCount: (left.dataKeptCount ?? 0) + (right.dataKeptCount ?? 0),
    ...(dataKept.length === 0 ? {} : { dataKept }),
    ...mergedSkips(left, right),
    ...(undo === undefined ? {} : { undo }),
  };
}

/** `job.remove` in runs of ids, each run joining the Undo of the ones before, so one Undo brings back every job removed. */
export async function removeChunked(api: EngineApi, params: JobRemoveParams): Promise<Sent<RemoveResult>> {
  if (params.ids === undefined) {
    return api.jobRemove(params);
  }
  const runs = chunks(params.ids);
  let result = await first(runs, (ids) => api.jobRemove({ ...params, ids }));
  for (const [index, run] of runs.entries()) {
    if (index === 0) {
      continue;
    }
    try {
      const next = await api.jobRemove({ ...params, ids: run, ...(result.undo === undefined ? {} : { undo: result.undo }) });
      result = mergedRemovals(result, next);
    } catch (error) {
      return stopped(result, runs, index, error);
    }
  }
  return result;
}
