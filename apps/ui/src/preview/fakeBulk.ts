// What the fake engine's commands on jobs named by id answer, under the
// engine's rule (ARCHITECTURE §9.2): a job they cannot change is skipped
// with its reason, the rest change, and a result lists the first 1,000
// skipped, beside what the listing rule lists of the jobs it changed.

import type { JobView, RemoveResult, SkipReason, SkippedJob, StateGroup } from "../engine/rpc.gen";
import type { Selection } from "./fakeJobTypes";
import { type Listing, LISTING } from "./fakeListing";

/** The most skipped jobs, and refused data, a result lists. */
export const LISTED = LISTING.maxEntries;

/** The jobs a command skipped, as a result says them. */
export type Skips = { skipped?: SkippedJob[]; skippedCount: number };

/** Why the command skipped the job `id`, or `undefined` when it changed it. */
export type SkipOf = (id: string) => SkipReason | undefined;

/** The jobs a selection's `ids` named that the command skipped; a filter passes over them and lists none. */
export function skipsOf(selection: Selection, skipOf: SkipOf): Skips {
  const skipped = (selection.ids ?? []).flatMap((id) => {
    const reason = skipOf(id);
    return reason === undefined ? [] : [{ id, reason }];
  });
  return { skippedCount: skipped.length, ...(skipped.length === 0 ? {} : { skipped: skipped.slice(0, LISTED) }) };
}

/** What `job.pause`, `job.resume`, `job.retry`, and `job.move` skipped: a job the command left as it was is gone or not allowed in its state. */
export function skippedAmong(selection: Selection, changed: readonly JobView[], exists: (id: string) => boolean): Skips {
  const ids = new Set(changed.map((entry) => entry.id));
  return skipsOf(selection, (id) => (ids.has(id) ? undefined : exists(id) ? "not_allowed" : "gone"));
}

/** `job.remove` and `job.forget`: the ids of the first removed jobs `listing` lists. */
export function removeResult(removed: readonly string[], skips: Skips, listing: Listing): RemoveResult {
  return { removedCount: removed.length, ids: removed.slice(0, listing.maxIds), trashedCount: 0, dataKeptCount: 0, ...skips };
}

/** Whether a job in `state` is in the group a removal's `expect` names. */
export function isInGroup(state: string, expect: StateGroup | undefined): boolean {
  return expect === undefined || (state === "complete") === (expect === "finished");
}
