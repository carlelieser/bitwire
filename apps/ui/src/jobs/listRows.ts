// What the job list's window holds: the ids read so far in the list's
// order, the rows of some of them, the count, and the selected jobs kept on
// screen after they left the list (FEATURES §5 "Sorting and order").

import type { JobView } from "../engine/rpc.gen";
import { IdOrder, type Meter } from "./listOrder";
import { stateRow } from "./rowUpdates";
import type { Row } from "./tableOrder";

/** How many of the last page's ids mark where the order read ends. */
const EDGE = 8;

/** What a check of touched jobs moves; see `WindowRows.apply`. */
export interface Moves {
  out: ReadonlySet<string>;
  after: ReadonlyMap<string, string | null>;
  kept: readonly string[];
  matched: readonly string[];
}

/**
 * Nothing in the order is read again from the middle: after lost events it
 * is read from the top behind the order shown (`beginFresh`), which takes
 * its place whole (`adopt`). So no id needs to know whether it was moved.
 */
export class WindowRows {
  private readonly order: IdOrder;
  private readonly rows = new Map<string, Row>();
  private readonly outside = new Set<string>();
  private pinned: ReadonlySet<string> = new Set();
  private readonly awaiting = new Set<string>();
  private pages = 0;
  private lastPage: readonly string[] = [];
  /** While a read from the top comes in behind the order shown: its ids, and the jobs whose rows it read. */
  private fresh: { order: IdOrder; read: Set<string>; count: number | undefined; edge: readonly string[]; isSameList: boolean } | null = null;
  /** Rows kept from before a read from the top: shown until read again, and let go once out of reach. */
  private readonly stale = new Set<string>();
  /** How many jobs the list holds in all, from the engine. */
  count: number | undefined;
  private readonly meter: Meter;
  /** The most rows held; past it, rows far from view are let go. */
  private readonly maxRows: number;

  /** `onOrder`: the order shown changed, however it did. */
  constructor(meter: Meter, maxRows: number, onOrder: () => void) {
    this.meter = meter;
    this.maxRows = maxRows;
    this.order = new IdOrder(meter, onOrder);
  }

  ids(): readonly string[] {
    return this.order.ids();
  }

  /** The job's index in the order read; -1 when it is not in it. */
  indexOf(id: string): number {
    return this.order.indexOf(id);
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

  /** Whether the job's id is in the order read. */
  isRead(id: string): boolean {
    return this.order.has(id);
  }

  /** The last ids of the latest page read, where the order read ends in the list's own order. */
  get edge(): readonly string[] {
    return this.lastPage;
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
  beginFresh(isSameList: boolean): void {
    this.fresh = { order: new IdOrder(this.meter), read: new Set(), count: undefined, edge: [], isSameList };
  }

  /** How many ids the read from the top behind the order shown has; `undefined` when there is none. */
  get freshLength(): number | undefined {
    return this.fresh?.order.length;
  }

  /**
   * The read from the top takes the place of the order shown: rows it did
   * not read stay, marked stale, until read again or out of reach, so the
   * view shows them until their fresh ones come. Nothing else read before it
   * is trusted, but the marked rows of selected jobs it does not list: they
   * go to the top, still marked, as after a change of filters, and their
   * jobs are checked again.
   */
  adopt(): void {
    const fresh = this.fresh;
    if (fresh === null) {
      return;
    }
    this.fresh = null;
    /** Marks say a job no longer matches this list: a new list's are its own to make. */
    const marked = fresh.isSameList ? [...this.outside].filter((id) => this.pinned.has(id) && !fresh.order.has(id)) : [];
    this.order.replace([...marked, ...fresh.order.ids()]);
    this.outside.clear();
    marked.forEach((id) => this.outside.add(id));
    this.awaiting.clear();
    this.lastPage = fresh.edge;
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
    this.awaiting.clear();
    this.lastPage = [];
    [...this.rows.keys()].filter((id) => !this.pinned.has(id)).forEach((id) => (this.rows.delete(id), this.stale.delete(id)));
    this.count = count;
  }

  /**
   * A page of ids, after those read, or those of the read from the top behind
   * the order shown; an id read before is shown once, where it was, unless it
   * awaited this page.
   */
  append(ids: readonly string[]): void {
    this.pages += 1;
    if (this.fresh !== null) {
      this.fresh.order.append(ids);
      this.fresh.edge = ids.slice(-EDGE);
      return;
    }
    ids.filter((id) => this.awaiting.delete(id)).forEach((id) => this.order.remove(id));
    this.order.append(ids);
    this.lastPage = ids.slice(-EDGE);
  }

  /** A selected job that matches but sorts past the rows read stays where it is until the page that brings it moves it there. */
  awaitPage(id: string): void {
    this.awaiting.add(id);
  }

  /** Whether the selected job waits where it was for the page that brings it, out of the order read. */
  isAwaiting(id: string): boolean {
    return this.awaiting.has(id);
  }

  /** A job a check places anew waits for no page it waited for before. */
  unawait(id: string): void {
    this.awaiting.delete(id);
  }

  /** How many pages of ids have come, so a check can tell whether the order grew under it. */
  get pageCount(): number {
    return this.pages;
  }

  take(jobs: readonly JobView[]): void {
    jobs.forEach((job) => this.rows.set(job.id, stateRow(job, this.rows.get(job.id))));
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
    this.fresh?.order.remove(id);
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

  /**
   * Selected jobs; returns whether a row left with its selection: a marked
   * row, or one that sorts past the rows read and waited for its page,
   * which now leaves for that page to bring.
   */
  pin(ids: ReadonlySet<string>): boolean {
    this.pinned = ids;
    const released = [...this.outside].filter((id) => !ids.has(id));
    released.forEach((id) => this.drop(id));
    const unawaited = [...this.awaiting].filter((id) => !ids.has(id));
    unawaited.forEach((id) => (this.awaiting.delete(id), this.order.remove(id)));
    return released.length + unawaited.length > 0;
  }

  /**
   * Applies what a check of touched jobs found, to the order as it is now:
   * the jobs in `out` leave their places, each job of `after` goes after the
   * id it names (`null`: first), selected jobs that no longer match stay,
   * marked, and jobs that match lose the mark.
   */
  apply(moves: Moves, count: number): void {
    const following = new Map<string | null, string[]>();
    moves.after.forEach((anchor, id) => following.set(anchor, [...(following.get(anchor) ?? []), id]));
    const order = [...(following.get(null) ?? [])];
    for (const id of this.order.ids()) {
      if (!moves.out.has(id)) {
        order.push(id, ...(following.get(id) ?? []));
      }
    }
    this.order.replace(order);
    moves.kept.forEach((id) => this.outside.add(id));
    moves.matched.forEach((id) => this.outside.delete(id));
    [...moves.out].filter((id) => !this.order.has(id)).forEach((id) => (this.outside.delete(id), this.pinned.has(id) ? undefined : this.rows.delete(id)));
    this.count = count;
  }

  /** The order sorted anew, as a live sort does: every row it orders keeps its place, so none waits for a page any more. */
  reorder(order: readonly string[]): void {
    this.order.replace(order);
    this.awaiting.clear();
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

  private drop(id: string): void {
    this.stale.delete(id);
    this.outside.delete(id);
    this.rows.delete(id);
    this.order.remove(id);
  }
}
