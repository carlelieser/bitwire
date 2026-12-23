// Commands on more jobs than one engine call takes (ARCHITECTURE §9.2):
// the ids go in calls of at most `MAX_COMMAND_IDS`, one after another, and
// the results add up to one, so the person sees one toast and one Undo.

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

/** Sends `call` for each run of `ids`. The first call's failure is the command's; a later one's leaves its ids and the rest skipped. */
export function sendChunked(ids: readonly string[], call: (ids: string[]) => Promise<JobsResult>): Promise<JobsResult> {
  return sendRuns(chunks(ids), call);
}

/** Sends `call` for each of `runs`, in order, as `sendChunked` does. */
export async function sendRuns(runs: readonly string[][], call: (ids: string[]) => Promise<JobsResult>): Promise<JobsResult> {
  let result = await call(runs[0] ?? []);
  for (const [index, run] of runs.entries()) {
    if (index === 0) {
      continue;
    }
    try {
      result = mergedJobs(result, await call(run));
    } catch {
      return { ...result, ...mergedSkips(result, unreached(runs.slice(index).flat())) };
    }
  }
  return result;
}

function mergedRemovals(left: RemoveResult, right: RemoveResult): RemoveResult {
  const changedCount = (left.changedCount ?? 0) + (right.changedCount ?? 0);
  const dataKept = [...(left.dataKept ?? []), ...(right.dataKept ?? [])].slice(0, LISTED);
  const undo = right.undo ?? left.undo;
  return {
    changedCount,
    ids: mergedIds(left, right),
    trashedCount: (left.trashedCount ?? 0) + (right.trashedCount ?? 0),
    dataKeptCount: (left.dataKeptCount ?? 0) + (right.dataKeptCount ?? 0),
    ...(dataKept.length === 0 ? {} : { dataKept }),
    ...mergedSkips(left, right),
    ...(undo === undefined ? {} : { undo }),
  };
}

/** `job.remove` in runs of ids, each run joining the Undo of the ones before, so one Undo brings back every job removed. */
export async function removeChunked(api: EngineApi, params: JobRemoveParams): Promise<RemoveResult> {
  if (params.ids === undefined) {
    return api.jobRemove(params);
  }
  const runs = chunks(params.ids);
  let result = await api.jobRemove({ ...params, ids: runs[0] ?? [] });
  for (const [index, run] of runs.entries()) {
    if (index === 0) {
      continue;
    }
    try {
      const next = await api.jobRemove({ ...params, ids: run, ...(result.undo === undefined ? {} : { undo: result.undo }) });
      result = mergedRemovals(result, next);
    } catch {
      return { ...result, ...mergedSkips(result, unreached(runs.slice(index).flat())) };
    }
  }
  return result;
}
