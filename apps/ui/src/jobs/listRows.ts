// What the job list's window holds: the ids read so far in the list's
// order, the rows of some of them, the count, and the selected jobs kept on
// screen after they left the list (FEATURES §5 "Sorting and order").

import type { JobView } from "../engine/rpc.gen";
import { IdOrder, type Meter } from "./listOrder";
import { readRow } from "./rowUpdates";
import type { Row } from "./tableOrder";

/** The ids of `order` whose index differs in `next`. */
function relocated(order: IdOrder, next: readonly string[]): string[] {
  return next.filter((id, at) => order.has(id) && order.indexOf(id) !== at);
}

/**
 * The order's one rule for reading it again from a page's checkpoint: a page
 * read began after an id, and may be read again from there only while that
 * id stands where its page put it. Every change to the order goes through
 * `arrange`, naming the ids it moved; a moved id is trusted again only when a
 * page places it anew. `readPlace` tells the two apart.
 */
export class WindowRows {
  private readonly order: IdOrder;
  private readonly rows = new Map<string, Row>();
  private readonly outside = new Set<string>();
  private pinned: ReadonlySet<string> = new Set();
  /** Ids moved since a page placed them, so no checkpoint may begin after them. */
  private readonly moved = new Set<string>();
  /** While a read from the top comes in behind the order shown: its ids, and the jobs whose rows it read. */
  private fresh: { order: IdOrder; read: Set<string>; count: number | undefined } | null = null;
  /** Rows kept from before a read from the top: shown until read again, and let go once out of reach. */
  private readonly stale = new Set<string>();
  /** How many jobs the list holds in all, from the engine. */
  count: number | undefined;
  private readonly meter: Meter;
  /** The most rows held; past it, rows far from view are let go. */
  private readonly maxRows: number;

  constructor(meter: Meter, maxRows: number) {
    this.meter = meter;
    this.maxRows = maxRows;
    this.order = new IdOrder(meter);
  }

  ids(): readonly string[] {
    return this.order.ids();
  }

  /** The job's index in the order read; -1 when it is not in it. */
  indexOf(id: string): number {
    return this.order.indexOf(id);
  }

  /** The job's index in the order read while it stands where its page put it; -1 once anything moved it, or when it is not in the order. */
  readPlace(id: string): number {
    return this.moved.has(id) ? -1 : this.order.indexOf(id);
  }

  /** How many ids are read. */
  get length(): number {
    return this.order.length;
  }

  row(id: string): Row | undefined {
    return this.rows.get(id);
  }

  get size(): number {
    return this.rows.size;
  }

  isOutside(id: string): boolean {
    return this.outside.has(id);
  }

  isPinned(id: string): boolean {
    return this.pinned.has(id);
  }

  /** Whether the row is one kept from before a read from the top, to be read again. */
  isStale(id: string): boolean {
    return this.stale.has(id);
  }

  /** A read from the top begins behind the order shown, which stays until `adopt`. */
  beginFresh(): void {
    this.fresh = { order: new IdOrder(this.meter), read: new Set(), count: undefined };
  }

  /** How many ids the read from the top behind the order shown has; `undefined` when there is none. */
  get freshLength(): number | undefined {
    return this.fresh?.order.length;
  }

  /**
   * The read from the top takes the place of the order shown: rows it did
   * not read stay, marked stale, until read again or out of reach, so the
   * view shows them until their fresh ones come. Nothing read before it is
   * trusted: no mark of a row that left the list stays.
   */
  adopt(): void {
    const fresh = this.fresh;
    if (fresh === null) {
      return;
    }
    this.fresh = null;
    this.order.replace(fresh.order.ids());
    this.outside.clear();
    this.moved.clear();
    [...this.rows.keys()].filter((id) => !fresh.read.has(id)).forEach((id) => this.stale.add(id));
    this.count = fresh.count;
  }

  /** No row held is trusted, as after lost events: each stays shown until read again, and goes once out of reach. */
  distrust(): void {
    [...this.rows.keys()].forEach((id) => this.stale.add(id));
  }

  /** Lets go of the stale rows outside `keep`; returns those inside it, to be read again. */
  forgetStale(keep: readonly string[]): string[] {
    const kept = new Set(keep);
    [...this.stale].filter((id) => !kept.has(id)).forEach((id) => (this.stale.delete(id), this.rows.delete(id)));
    return [...this.stale];
  }

  /** The list's count from the engine, for the read from the top behind the order shown while there is one. */
  counted(count: number | undefined): void {
    if (this.fresh === null) {
      this.count = count;
    } else {
      this.fresh.count = count;
    }
  }

  /** Nothing read; the rows of selected jobs stay, as they are wanted whatever the list. */
  clear(count: number | undefined): void {
    this.fresh = null;
    this.order.clear();
    this.outside.clear();
    this.moved.clear();
    [...this.rows.keys()].filter((id) => !this.pinned.has(id)).forEach((id) => (this.rows.delete(id), this.stale.delete(id)));
    this.count = count;
  }

  /** A page of ids, after those read, or those of the read from the top behind the order shown; an id read before is shown once. */
  append(ids: readonly string[]): void {
    if (this.fresh !== null) {
      this.fresh.order.append(ids);
      return;
    }
    ids.filter((id) => !this.order.has(id)).forEach((id) => this.moved.delete(id));
    this.order.append(ids);
  }

  /** The order up to `index`, to be read again from there on; the rows stay until read again. */
  cut(index: number): void {
    this.arrange(this.order.ids().slice(0, index), []);
    this.outside.clear();
  }

  /** The first page read again: its ids lead the order, the rest keep theirs, and its count is the list's. */
  lead(ids: readonly string[], jobs: readonly JobView[], count: number | undefined): void {
    const first = new Set(ids);
    const next = [...ids, ...this.order.ids().filter((id) => !first.has(id))];
    this.arrange(next, relocated(this.order, ids));
    this.take(jobs);
    this.count = count;
  }

  take(jobs: readonly JobView[]): void {
    jobs.forEach((job) => this.rows.set(job.id, readRow(job, this.rows.get(job.id))));
    jobs.forEach((job) => (this.stale.delete(job.id), this.fresh?.read.add(job.id)));
  }

  /** Stores a row an event brought, for a job whose row is held; returns whether it was. */
  update(id: string, change: (row: Row) => Row): boolean {
    const row = this.rows.get(id);
    if (row !== undefined) {
      this.rows.set(id, change(row));
    }
    return row !== undefined;
  }

  /** The job is gone: it leaves everything, the read from the top behind the order shown too, and the count if it was in it. */
  remove(id: string): void {
    const isCounted = this.order.has(id) && !this.outside.has(id);
    if (isCounted && this.count !== undefined) {
      this.count -= 1;
    }
    const isFreshCounted = this.fresh?.order.remove(id) === true && this.fresh.count !== undefined;
    if (isFreshCounted) {
      (this.fresh as { count: number }).count -= 1;
    }
    this.drop(id);
  }

  /** A job that no longer matches leaves the count and the list, unless selected: then it stays, marked. */
  leave(id: string): void {
    if (!this.order.has(id) || this.outside.has(id)) {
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
    this.arrange(order, relocated(this.order, order));
    marks.kept.forEach((id) => this.outside.add(id));
    marks.rejoined.forEach((id) => this.outside.delete(id));
    [...this.outside].filter((id) => !this.order.has(id)).forEach((id) => this.outside.delete(id));
    [...this.rows.keys()].filter((id) => !this.order.has(id) && !this.pinned.has(id)).forEach((id) => this.rows.delete(id));
    this.count = count;
  }

  /** The order sorted anew, as a live sort does: every id it moves is moved. */
  reorder(order: readonly string[]): void {
    this.arrange(order, relocated(this.order, order));
  }

  /** Lets go of rows outside `keep` once more than the most rows are held; selected ones stay. */
  evict(first: number, last: number): void {
    if (this.rows.size <= this.maxRows) {
      return;
    }
    const keep = new Set(this.order.ids().slice(Math.max(0, first - this.maxRows / 4), last + this.maxRows / 4));
    this.meter.count(keep.size + this.rows.size);
    [...this.rows.keys()].filter((id) => !keep.has(id) && !this.pinned.has(id)).forEach((id) => this.rows.delete(id));
  }

  /** The order becomes `order`; `moved` names the ids it moved, and the ids it lets go are forgotten. */
  private arrange(order: readonly string[], moved: readonly string[]): void {
    this.order.replace(order);
    moved.forEach((id) => this.moved.add(id));
    [...this.moved].filter((id) => !this.order.has(id)).forEach((id) => this.moved.delete(id));
  }

  private drop(id: string): void {
    this.stale.delete(id);
    this.moved.delete(id);
    this.outside.delete(id);
    this.rows.delete(id);
    this.order.remove(id);
  }
}
