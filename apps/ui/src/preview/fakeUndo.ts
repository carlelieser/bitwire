// Undo for the fake engine's removals (FEATURES §5.1 "Confirmation
// dialogs"), going the way the scenario says.

import type { JobRemoveParams, JobRestoreParams, RemoveResult, RestoreResult } from "../engine/rpc.gen";
import { isInGroup, removeResult, type SkipOf } from "./fakeBulk";
import type { FakeJobs } from "./fakeJobs";
import type { Taken } from "./fakeJobTypes";
import { refused } from "./refusals";

/** What Undo does: everything comes back, the rows come back without files the Trash no longer holds, or the removal is final already. */
export type UndoPlan = "restores" | "filesGone" | "expired";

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
  ) {}

  /** As the engine: a job outside the group `expect` names stays, and one whose unfinished data was deleted cannot come back. */
  remove(params: JobRemoveParams): RemoveResult {
    const selected = this.jobs.select(params);
    const fitting = selected.filter((entry) => isInGroup(entry.state, params.expect));
    const taken = this.jobs.take(fitting.map((entry) => entry.id));
    const removed = taken.map(({ entry }) => entry.id);
    const removedIds = new Set(removed);
    const selectedIds = new Set(selected.map((entry) => entry.id));
    const skipOf: SkipOf = (id) => (removedIds.has(id) ? undefined : selectedIds.has(id) ? "state_changed" : "gone");
    const isTrashed = params.deleteData === true;
    const trashedCount = isTrashed ? taken.filter(({ entry }) => entry.state === "complete" && entry.fileReplaced !== true).length : 0;
    const result = { ...removeResult(params, removed, skipOf), trashedCount };
    const kept = taken.filter(({ entry }) => entry.state === "complete" || params.deleteData === false);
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
    const filesNotRestored = isGone ? jobs.filter((entry) => entry.state === "complete").map((entry) => entry.id) : [];
    return { jobs, restoredCount: jobs.length, filesNotRestored, filesNotRestoredCount: filesNotRestored.length };
  }
}
