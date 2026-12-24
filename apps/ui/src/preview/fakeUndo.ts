// Undo for the fake engine's removals (FEATURES §5.1 "Confirmation
// dialogs"), going the way the scenario says.

import type { JobRemoveParams, JobRestoreParams, RemoveResult, RestoreResult } from "../engine/rpc.gen";
import type { FakeJobs } from "./fakeJobs";
import { type Listing, restoreResult } from "./fakeListing";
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
    private readonly listing: Listing,
  ) {}

  /** As the engine: a job whose unfinished data was deleted cannot come back. */
  remove(params: JobRemoveParams): RemoveResult {
    const taken = this.jobs.take(this.jobs.select(params).map((entry) => entry.id));
    const removed = taken.map(({ entry }) => entry.id);
    const kept = taken.filter(({ entry }) => entry.state === "complete" || params.deleteData === false);
    if (kept.length === 0) {
      return { removed };
    }
    const undo = `undo-${this.next++}`;
    this.held.set(undo, { taken: kept, isTrashed: params.deleteData === true });
    return { removed, undo };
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
    return { ...restoreResult(jobs, this.listing), filesNotRestored: missing.slice(0, this.listing.maxIds), filesNotRestoredCount: missing.length };
  }
}
