// What an engine event asks of a search that shows a query (ARCHITECTURE
// §9.2): the query matches a job's name, URL, and host, so only a job that is
// added or removed, or whose name or input changed, can change who matches.

import type { JobView } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";
import type { Change } from "./table";

/** Past this many renamed jobs the whole answer is read again, which is less than one read for each. */
const MAX_RENAMED_READS = 8;

export type SearchEvent =
  | { kind: "added"; createdAt: number }
  | { kind: "renamed"; id: string; createdAt: number }
  | { kind: "removed"; id: string }
  | { kind: "resync" };

/** The event a notification is to a search, given what the table made of it; `undefined` when it cannot change who matches. */
export function searchEventOf(notification: EngineNotification, change: Change): SearchEvent | undefined {
  const params = notification.params as { id?: string; job?: JobView; view?: JobView };
  const job = notification.method === "job.state" ? params.view : params.job;
  switch (notification.method) {
    case "job.added":
      return params.job === undefined ? undefined : { kind: "added", createdAt: params.job.createdAt };
    case "job.updated":
    case "job.state":
      return change === "identity" && job !== undefined ? { kind: "renamed", id: job.id, createdAt: job.createdAt } : undefined;
    case "job.removed":
      return params.id === undefined ? undefined : { kind: "removed", id: params.id };
    case "events.resync":
      return { kind: "resync" };
    default:
      return undefined;
  }
}

export type ReadPlan =
  | { kind: "all" }
  | { kind: "changes"; addedSince: number | undefined; renamed: ReadonlyMap<string, number> };

/** What the next read has to learn: all of the answer, or only what the events since the last read touched. */
export class PendingWork {
  private isAll = false;
  private addedSince: number | undefined;
  private renamed = new Map<string, number>();

  isEmpty(): boolean {
    return !this.isAll && this.addedSince === undefined && this.renamed.size === 0;
  }

  readAll(): void {
    this.isAll = true;
  }

  add(event: SearchEvent): void {
    switch (event.kind) {
      case "added":
        this.addedSince = Math.min(this.addedSince ?? event.createdAt, event.createdAt);
        break;
      case "renamed":
        this.renamed.set(event.id, event.createdAt);
        this.isAll ||= this.renamed.size > MAX_RENAMED_READS;
        break;
      case "removed":
        this.renamed.delete(event.id);
        break;
      case "resync":
        this.readAll();
    }
  }

  /** The plan for the next read, and the work is done: new events start the next. */
  take(): ReadPlan {
    const plan: ReadPlan = this.isAll ? { kind: "all" } : { kind: "changes", addedSince: this.addedSince, renamed: this.renamed };
    this.isAll = false;
    this.addedSince = undefined;
    this.renamed = new Map();
    return plan;
  }
}
