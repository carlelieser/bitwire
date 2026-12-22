// What an engine event asks of a search (ARCHITECTURE §9.2). Only a job that
// is added or removed, or whose words, state, queue, or total size changed,
// can change who matches, and only when the query or a filter looks at that.

import type { JobView } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";
import type { SearchScope } from "./searchState";
import type { Touch } from "./jobTouch";

/** Past this many changed jobs the whole answer is read again, which is less than one read for each. */
const MAX_CHANGED_READS = 8;

export type SearchEvent =
  | { kind: "added"; createdAt: number }
  | { kind: "changed"; touch: Touch }
  | { kind: "removed"; id: string }
  | { kind: "resync" };

/** The events a notification is to a search, given what the table made of it. */
export function searchEventsOf(notification: EngineNotification, touches: readonly Touch[]): SearchEvent[] {
  const params = notification.params as { id?: string; job?: JobView };
  switch (notification.method) {
    case "job.added":
      return params.job === undefined ? [] : [{ kind: "added", createdAt: params.job.createdAt }];
    case "job.updated":
    case "job.state":
    case "job.progress":
      return touches.map((touch): SearchEvent => ({ kind: "changed", touch }));
    case "job.removed":
      return params.id === undefined ? [] : [{ kind: "removed", id: params.id }];
    case "events.resync":
      return [{ kind: "resync" }];
    default:
      return [];
  }
}

/** Whether what a job changed is something the query or a filter looks at. */
export function isLookedAt(touch: Touch, scope: SearchScope): boolean {
  const { filters } = scope;
  const isSized = filters.minSize !== undefined || filters.maxSize !== undefined;
  const looks = [touch.isName && scope.query !== "", touch.isState && filters.states !== undefined, touch.isQueue && filters.queue !== undefined, touch.isSize && isSized];
  return looks.some(Boolean);
}

export type ReadPlan =
  | { kind: "all" }
  | { kind: "changes"; addedSince: number | undefined; changed: ReadonlyMap<string, number> };

/** What the next read has to learn: all of the answer, or only what the events since the last read touched. */
export class PendingWork {
  private isAll = false;
  private addedSince: number | undefined;
  private changed = new Map<string, number>();

  isEmpty(): boolean {
    return !this.isAll && this.addedSince === undefined && this.changed.size === 0;
  }

  readAll(): void {
    this.isAll = true;
  }

  add(event: SearchEvent): void {
    switch (event.kind) {
      case "added":
        this.addedSince = Math.min(this.addedSince ?? event.createdAt, event.createdAt);
        break;
      case "changed":
        this.changed.set(event.touch.id, event.touch.createdAt);
        this.isAll ||= this.changed.size > MAX_CHANGED_READS;
        break;
      case "removed":
        this.changed.delete(event.id);
        break;
      case "resync":
        this.readAll();
    }
  }

  /** The plan for the next read, and the work is done: new events start the next. */
  take(): ReadPlan {
    const plan: ReadPlan = this.isAll ? { kind: "all" } : { kind: "changes", addedSince: this.addedSince, changed: this.changed };
    this.isAll = false;
    this.addedSince = undefined;
    this.changed = new Map();
    return plan;
  }
}
