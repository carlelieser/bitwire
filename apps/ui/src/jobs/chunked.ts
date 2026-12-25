// Splits a command over more ids than one engine call takes into runs whose results merge into one (ARCHITECTURE §9.2).

import { isOutcomeUnknown } from "../engine/errors";
import type { EngineApi, JobRemoveParams, JobsResult, RemoveResult, SkippedJob } from "../engine/rpc.gen";
import type { Skips } from "./skipped";

/** The most ids one engine call takes: `bw_core::api::select::MAX_COMMAND_IDS`, which the schema states only in prose (ARCHITECTURE §9.2). */
export const MAX_COMMAND_IDS = 250_000;

const LISTED = 1_000;
const LISTED_IDS = 100_000;

function mergedIds(left: { ids?: string[] }, right: { ids?: string[] }): string[] {
  return [...(left.ids ?? []), ...(right.ids ?? [])].slice(0, LISTED_IDS);
}

export function chunks<T>(ids: readonly T[], size: number = MAX_COMMAND_IDS): T[][] {
  const runs: T[][] = [];
  for (let start = 0; start < ids.length; start += size) {
    runs.push(ids.slice(start, start + size));
  }
  return runs;
}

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

/** The run of a long action whose connection closed before the engine answered: its outcome is unknown, and the runs after it were never sent. */
export interface Lost {
  error: unknown;
  ids: readonly string[];
  unsent: number;
}

export class LostRun extends Error {
  readonly lost: Lost;

  constructor(lost: Lost) {
    // No message: it is never shown; `failedActionToast` words it.
    super();
    this.name = "LostRun";
    this.lost = lost;
  }
}

export type Sent<Result> = Result & { lost?: Lost };

/** The first run's failure is the action's: a lost one as a [`LostRun`] when runs came after it. */
async function first<Result>(runs: readonly string[][], call: (ids: string[]) => Promise<Result>): Promise<Result> {
  try {
    return await call(runs[0] ?? []);
  } catch (error) {
    throw runs.length > 1 && isOutcomeUnknown(error) ? new LostRun({ error, ids: runs[0] ?? [], unsent: runs.slice(1).flat().length }) : error;
  }
}

function stopped<Result extends Skips>(result: Result, runs: readonly string[][], index: number, error: unknown): Sent<Result> {
  if (isOutcomeUnknown(error)) {
    return { ...result, lost: { error, ids: runs[index] ?? [], unsent: runs.slice(index + 1).flat().length } };
  }
  return { ...result, ...mergedSkips(result, unreached(runs.slice(index).flat())) };
}

export function sendChunked(ids: readonly string[], call: (ids: string[]) => Promise<JobsResult>): Promise<Sent<JobsResult>> {
  return sendRuns(chunks(ids), call);
}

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

/** Each run joins the Undo of the ones before, so one Undo restores every removed job. */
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
