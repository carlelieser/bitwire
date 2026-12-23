// How much of what can happen to the job list's window a run of model
// sequences made happen, so a generator that stopped reaching deep pages,
// lost changes, answers out of turn, or refusals fails rather than passing
// on easy sequences.

import { expect } from "vitest";

export interface Coverage {
  /** Steps ended with the view past the third page of ids. */
  deepViews: number;
  /** Reads again after changes the window did not hear of. */
  resyncs: number;
  /** Changes that moved a listed job into, out of, or across the view. */
  movesAcrossView: number;
  /** Answers let through before an older one still waiting. */
  outOfOrder: number;
  /** Reads the engine refused for what they asked. */
  refusals: number;
  /** Reads refused for a cursor the engine no longer takes. */
  cursorRefusals: number;
  /** Reads that failed as the busy engine fails them, and were tried again. */
  busy: number;
  /** Sorts by a live value ordered. */
  liveSorts: number;
  /** Changes of live values: ticks of the engine's downloads. */
  ticks: number;
  /** Selections of a range reaching rows not read. */
  ranges: number;
  /** Reorders of jobs in the engine's order. */
  reorders: number;
  /** Bulk actions given on a selection. */
  bulkActions: number;
  /** Steps ended with a selected job waiting for its page where it was. */
  awaitedSteps: number;
  /** Selected jobs deselected while they waited for their page. */
  deselectedWaiting: number;
  /** Lost events while rows were marked as no longer matching. */
  resyncsMarked: number;
}

export function noCoverage(): Coverage {
  return { deepViews: 0, resyncs: 0, movesAcrossView: 0, outOfOrder: 0, refusals: 0, cursorRefusals: 0, busy: 0, liveSorts: 0, ticks: 0, ranges: 0, reorders: 0, bulkActions: 0, awaitedSteps: 0, deselectedWaiting: 0, resyncsMarked: 0 };
}

export function addCoverage(total: Coverage, run: Coverage): void {
  for (const key of Object.keys(total) as (keyof Coverage)[]) {
    total[key] += run[key];
  }
}

/** Each count at least its minimum. */
export function expectCoverage(total: Coverage, minimum: Partial<Coverage>): void {
  const short = Object.entries(minimum).filter(([key, least]) => total[key as keyof Coverage] < (least as number));
  expect(short.map(([key]) => key), `counts across the seeds: ${JSON.stringify(total)}`).toEqual([]);
}
