// Undo for the fake engine's removals (FEATURES §5.1 "Confirmation
// dialogs"), going the way the scenario says.

import type { JobRemoveParams, JobRestoreParams, RemoveResult, RestoreResult } from "../engine/rpc.gen";
import { isInGroup, LISTED, removeResult, type SkipOf, skipsOf } from "./fakeBulk";
import type { FakeJobs } from "./fakeJobs";
import { type Listing, restoreResult } from "./fakeListing";
import type { Taken } from "./fakeJobTypes";
import { refused } from "./refusals";

/** What Undo does: everything comes back, the rows come back without files the Trash no longer holds, the removal is final already, or the disk refused every file and part a removal would move or delete, so each stayed and comes back with Undo. */
export type UndoPlan = "restores" | "filesGone" | "expired" | "dataKept";

interface Held {
  taken: Taken[];
  isTrashed: boolean;
}

export class FakeUndo {
  private readonly held = new Map<string, Held>();
  private next = 1;

  constructor(
    private readonly jobs: FakeJobs,
    private readonly plan: UndoPlan,
    private readonly listing: Listing,
  ) {}

  /** As the engine: a job outside the group `expect` names stays, judged by its group and not its exact state; one whose unfinished data was deleted cannot come back; `undo` adds the jobs to an earlier removal. */
  remove(params: JobRemoveParams): RemoveResult {
    const into = params.undo === undefined ? undefined : this.held.get(params.undo);
    if (params.undo !== undefined && (into === undefined || this.plan === "expired")) {
      throw refused({ kind: "not_found" }, "that removal is final now");
    }
    const selected = this.jobs.select(params);
    const fitting = selected.filter((entry) => isInGroup(entry.state, params.expect));
    const taken = this.jobs.take(fitting.map((entry) => entry.id));
    const removed = taken.map(({ entry }) => entry.id);
    const removedIds = new Set(removed);
    const selectedIds = new Set(selected.map((entry) => entry.id));
    const skipOf: SkipOf = (id) => (removedIds.has(id) ? undefined : selectedIds.has(id) ? "state_changed" : "gone");
    const isRefused = this.plan === "dataKept";
    const isTrashed = params.deleteData === true && !isRefused;
    const trashedCount = isTrashed ? taken.filter(({ entry }) => entry.state === "complete" && entry.fileReplaced !== true).length : 0;
    const stayed = isRefused ? taken.filter(({ entry }) => hasDataToDeal(entry.state, params.deleteData)) : [];
    const result = { ...removeResult(removed, skipsOf(params, skipOf), this.listing), trashedCount, ...keptResult(stayed) };
    const kept = taken.filter(({ entry }) => entry.state === "complete" || params.deleteData === false || isRefused);
    if (into !== undefined && params.undo !== undefined) {
      into.taken = into.taken.concat(kept);
      into.isTrashed ||= isTrashed;
      return { ...result, undo: params.undo };
    }
    if (kept.length === 0) {
      return result;
    }
    const undo = `undo-${this.next++}`;
    this.held.set(undo, { taken: kept, isTrashed });
    return { ...result, undo };
  }

  restore({ undo }: JobRestoreParams): RestoreResult {
    const held = this.held.get(undo);
    if (held === undefined || this.plan === "expired") {
      throw refused({ kind: "not_found" }, "that removal is final now");
    }
    this.held.delete(undo);
    const jobs = this.jobs.putBack(held.taken);
    const isGone = held.isTrashed && this.plan === "filesGone";
    const missing = isGone ? jobs.filter((entry) => entry.state === "complete").map((entry) => entry.id) : [];
    return { ...restoreResult(jobs, this.listing), filesNotRestored: missing.slice(0, this.listing.maxIds), filesNotRestoredCount: missing.length, remainingCount: 0 };
  }
}

/** Whether a removal would move the job's file to the Trash or delete its part. */
function hasDataToDeal(state: string, deleteData: boolean | undefined): boolean {
  return state === "complete" ? deleteData === true : deleteData !== false;
}

function keptResult(refused: readonly Taken[]): Pick<RemoveResult, "dataKept" | "dataKeptCount"> {
  if (refused.length === 0) {
    return {};
  }
  const dataKept = refused.slice(0, LISTED).map(({ entry }) => ({ id: entry.id, storage: "permission_denied" as const }));
  return { dataKept, dataKeptCount: refused.length };
}
