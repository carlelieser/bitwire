// What the fake engine's commands on jobs named by id answer, under the
// engine's rule (ARCHITECTURE §9.2): a job they cannot change is skipped
// with its reason, the rest change, and a result lists the first 1,000 of
// each, with the ids of the first 100,000 it changed.

import type { JobView, JobsResult, RemoveResult, SkipReason, SkippedJob, StateGroup } from "../engine/rpc.gen";
import type { Selection } from "./fakeJobTypes";

export const LISTED = 1_000;
export const LISTED_IDS = 100_000;

/** Why the command skipped the job `id`, or `undefined` when it changed it. */
export type SkipOf = (id: string) => SkipReason | undefined;

/** The jobs a selection's `ids` named that the command skipped; a filter passes over them and lists none. */
export function skipsOf(selection: Selection, skipOf: SkipOf): { skipped?: SkippedJob[]; skippedCount: number } {
  const skipped = (selection.ids ?? []).flatMap((id) => {
    const reason = skipOf(id);
    return reason === undefined ? [] : [{ id, reason }];
  });
  return { skippedCount: skipped.length, ...(skipped.length === 0 ? {} : { skipped: skipped.slice(0, LISTED) }) };
}

/** `job.pause`, `job.resume`, `job.retry`, `job.move`: a job the command left as it was is gone or not allowed in its state. */
export function jobsResult(selection: Selection, changed: JobView[], exists: (id: string) => boolean): JobsResult {
  const ids = new Set(changed.map((entry) => entry.id));
  const skipOf: SkipOf = (id) => (ids.has(id) ? undefined : exists(id) ? "not_allowed" : "gone");
  return { jobs: changed.slice(0, LISTED), changedCount: changed.length, ids: changed.slice(0, LISTED_IDS).map((entry) => entry.id), ...skipsOf(selection, skipOf) };
}

/** `job.remove` and `job.forget`. */
export function removeResult(selection: Selection, removed: string[], skipOf: SkipOf): RemoveResult {
  return { removedCount: removed.length, ids: removed.slice(0, LISTED_IDS), trashedCount: 0, dataKeptCount: 0, ...skipsOf(selection, skipOf) };
}

/** Whether a job in `state` is in the group a removal's `expect` names. */
export function isInGroup(state: string, expect: StateGroup | undefined): boolean {
  return expect === undefined || (state === "complete") === (expect === "finished");
}
