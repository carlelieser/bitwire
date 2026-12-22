// What the job list's window holds: the ids read so far in the list's
// order, the rows of some of them, the count, and the selected jobs kept on
// screen after they left the list (FEATURES §5 "Sorting and order").

import type { JobView } from "../engine/rpc.gen";
import { readRow } from "./rowUpdates";
import type { Row } from "./tableOrder";

/** The most rows held; past it, rows far from view are let go. */
export const MAX_ROWS = 2_000;

export class WindowRows {
  private order: string[] = [];
  private placed = new Set<string>();
  private readonly rows = new Map<string, Row>();
  private readonly outside = new Set<string>();
  private pinned: ReadonlySet<string> = new Set();
  /** How many jobs the list holds in all, from the engine. */
  count: number | undefined;

  ids(): readonly string[] {
    return this.order;
  }

  row(id: string): Row | undefined {
    return this.rows.get(id);
  }

  get size(): number {
    return this.rows.size;
  }

  isPlaced(id: string): boolean {
    return this.placed.has(id);
  }

  isOutside(id: string): boolean {
    return this.outside.has(id);
  }

  isPinned(id: string): boolean {
    return this.pinned.has(id);
  }

  /** Nothing read; the rows of selected jobs stay, as they are wanted whatever the list. */
  clear(count: number | undefined): void {
    this.order = [];
    this.placed = new Set();
    this.outside.clear();
    [...this.rows.keys()].filter((id) => !this.pinned.has(id)).forEach((id) => this.rows.delete(id));
    this.count = count;
  }

  /** A page of ids, after those read; an id read before is shown once. */
  append(ids: readonly string[]): void {
    const fresh = ids.filter((id) => !this.placed.has(id));
    fresh.forEach((id) => this.placed.add(id));
    this.order = [...this.order, ...fresh];
  }

  take(jobs: readonly JobView[]): void {
    jobs.forEach((job) => this.rows.set(job.id, readRow(job, this.rows.get(job.id))));
  }

  /** Stores a row an event brought, for a job whose row is held; returns whether it was. */
  update(id: string, change: (row: Row) => Row): boolean {
    const row = this.rows.get(id);
    if (row !== undefined) {
      this.rows.set(id, change(row));
    }
    return row !== undefined;
  }

  /** The job is gone: it leaves everything, and the count if it was in it. */
  remove(id: string): void {
    const isCounted = this.placed.has(id) && !this.outside.has(id);
    if (isCounted && this.count !== undefined) {
      this.count -= 1;
    }
    this.drop(id);
  }

  /** A job that no longer matches leaves the count and the list, unless selected: then it stays, marked. */
  leave(id: string): void {
    if (!this.placed.has(id) || this.outside.has(id)) {
      return;
    }
    this.count = this.count === undefined ? undefined : this.count - 1;
    if (this.pinned.has(id)) {
      this.outside.add(id);
      return;
    }
    this.drop(id);
  }

  /** Selected jobs; returns whether a marked row left with its selection. */
  pin(ids: ReadonlySet<string>): boolean {
    this.pinned = ids;
    const released = [...this.outside].filter((id) => !ids.has(id));
    released.forEach((id) => this.drop(id));
    return released.length > 0;
  }

  /** The order after events placed, moved, or let go of jobs: selected jobs that left stay, marked, and jobs that match again lose the mark. */
  settle(order: readonly string[], marks: { kept: readonly string[]; rejoined: readonly string[] }, count: number): void {
    this.order = [...order];
    this.placed = new Set(order);
    marks.kept.forEach((id) => this.outside.add(id));
    marks.rejoined.forEach((id) => this.outside.delete(id));
    [...this.outside].filter((id) => !this.placed.has(id)).forEach((id) => this.outside.delete(id));
    [...this.rows.keys()].filter((id) => !this.placed.has(id) && !this.pinned.has(id)).forEach((id) => this.rows.delete(id));
    this.count = count;
  }

  reorder(order: readonly string[]): void {
    this.order = [...order];
  }

  /** Lets go of rows outside `keep` once more than MAX_ROWS are held; selected ones stay. */
  evict(first: number, last: number): void {
    if (this.rows.size <= MAX_ROWS) {
      return;
    }
    const keep = new Set(this.order.slice(Math.max(0, first - MAX_ROWS / 4), last + MAX_ROWS / 4));
    [...this.rows.keys()].filter((id) => !keep.has(id) && !this.pinned.has(id)).forEach((id) => this.rows.delete(id));
  }

  private drop(id: string): void {
    this.outside.delete(id);
    this.rows.delete(id);
    if (this.placed.delete(id)) {
      this.order = this.order.filter((each) => each !== id);
    }
  }
}
