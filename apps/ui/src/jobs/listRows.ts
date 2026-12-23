// What the job list's window holds: the ids read so far in the list's
// order, the rows of some of them, the count, and the selected jobs kept on
// screen after they left the list (FEATURES §5 "Sorting and order").

import type { JobView } from "../engine/rpc.gen";
import { IdOrder, type Meter } from "./listOrder";
import { readRow } from "./rowUpdates";
import type { Row } from "./tableOrder";

/** The most rows held; past it, rows far from view are let go. */
export const MAX_ROWS = 2_000;

/** How many of the last page's ids mark where the order read ends. */
const EDGE = 8;

/** What a check of touched jobs moves; see `WindowRows.apply`. */
export interface Moves {
  out: ReadonlySet<string>;
  after: ReadonlyMap<string, string | null>;
  kept: readonly string[];
  matched: readonly string[];
}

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
  private readonly awaiting = new Set<string>();
  /** Jobs the engine said are gone since the selection last let go of them. */
  private readonly gone = new Set<string>();
  /** Ids moved since a page placed them, so no checkpoint may begin after them. */
  private readonly moved = new Set<string>();
  private pages = 0;
  private lastPage: readonly string[] = [];
  /** How many jobs the list holds in all, from the engine. */
  count: number | undefined;
  /** How many times the engine has given the count. */
  private reads = 0;
  private readonly meter: Meter;

  constructor(meter: Meter) {
    this.meter = meter;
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

  /** How many rows are marked as no longer matching: in the order, but not in the count. */
  get outsideCount(): number {
    return this.outside.size;
  }

  isPinned(id: string): boolean {
    return this.pinned.has(id);
  }

  pinnedIds(): string[] {
    return [...this.pinned];
  }

  /** Selected jobs the list no longer matches, not in the order read: they go first, marked, and are not counted; no page put them there. */
  keepOutside(ids: readonly string[]): void {
    const kept = ids.filter((id) => this.pinned.has(id) && !this.order.has(id));
    kept.forEach((id) => this.outside.add(id));
    this.arrange([...kept, ...this.order.ids()], kept);
  }

  /** Nothing read; the rows of selected jobs stay, as they are wanted whatever the list. */
  clear(count: number | undefined): void {
    this.order.clear();
    this.outside.clear();
    this.awaiting.clear();
    this.moved.clear();
    this.lastPage = [];
    [...this.rows.keys()].filter((id) => !this.pinned.has(id)).forEach((id) => this.rows.delete(id));
    this.count = count;
  }

  /** A page of ids, after those read; an id read before is shown once, where it was, unless it awaited this page. */
  append(ids: readonly string[]): void {
    ids.filter((id) => this.awaiting.delete(id)).forEach((id) => this.order.remove(id));
    ids.filter((id) => !this.order.has(id)).forEach((id) => this.moved.delete(id));
    this.order.append(ids);
    this.pages += 1;
    this.lastPage = ids.slice(-EDGE);
  }

  /** A selected job that matches but sorts past the rows read stays where it is until the page that brings it moves it there. */
  awaitPage(id: string): void {
    this.awaiting.add(id);
  }

  /** How many pages of ids have come, so a check can tell whether the order grew under it. */
  get pageCount(): number {
    return this.pages;
  }

  /** The order up to `index`, to be read again from there on; the rows stay until read again, and those kept keep their marks. */
  cut(index: number): void {
    this.arrange(this.order.ids().slice(0, index), []);
    [...this.outside].filter((id) => !this.order.has(id)).forEach((id) => this.outside.delete(id));
  }

  /** The first page read again: its ids lead the order, the rest keep theirs, and its count is the list's; a job it moves, or one moved before, is not where a page put it. */
  lead(ids: readonly string[], jobs: readonly JobView[], count: number | undefined): void {
    const first = new Set(ids);
    const next = [...ids, ...this.order.ids().filter((id) => !first.has(id))];
    this.arrange(next, relocated(this.order, ids));
    this.take(jobs);
    this.counted(count);
  }

  /** The engine gave the list's count. */
  counted(count: number | undefined): void {
    this.count = count;
    this.reads += 1;
  }

  /** Bumps each time the engine gives the list's count: its first page, and each check of what events touched. */
  get countReads(): number {
    return this.reads;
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
    const isCounted = this.order.has(id) && !this.outside.has(id);
    if (isCounted && this.count !== undefined) {
      this.count -= 1;
    }
    this.drop(id);
    this.gone.add(id);
  }

  /** Whether the job is in the order read or its row is held. */
  knows(id: string): boolean {
    return this.order.has(id) || this.rows.has(id);
  }

  /** The jobs gone since the last call, for the selection to let go of. */
  takeGone(): ReadonlySet<string> {
    const gone = new Set(this.gone);
    this.gone.clear();
    return gone;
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
    this.arrange(order, [...moves.after.keys()]);
    moves.kept.forEach((id) => this.outside.add(id));
    moves.matched.forEach((id) => this.outside.delete(id));
    [...moves.out].filter((id) => !this.order.has(id)).forEach((id) => (this.outside.delete(id), this.pinned.has(id) ? undefined : this.rows.delete(id)));
    this.counted(count);
  }

  /** The order sorted anew, as a live sort does: every id it moves is moved. */
  reorder(order: readonly string[]): void {
    this.arrange(order, relocated(this.order, order));
  }

  /**
   * Lets go of rows far from view once more than MAX_ROWS are held, selected
   * or not: a selection holds ids, and a row let go is read again by id when
   * it comes back into view.
   */
  evict(first: number, last: number): void {
    if (this.rows.size <= MAX_ROWS) {
      return;
    }
    const keep = new Set(this.order.ids().slice(Math.max(0, first - MAX_ROWS / 4), last + MAX_ROWS / 4));
    this.meter.count(keep.size + this.rows.size);
    [...this.rows.keys()].filter((id) => !keep.has(id)).forEach((id) => this.rows.delete(id));
  }

  /** The order becomes `order`; `moved` names the ids it moved, and the ids it lets go are forgotten. */
  private arrange(order: readonly string[], moved: readonly string[]): void {
    this.order.replace(order);
    moved.forEach((id) => this.moved.add(id));
    [...this.moved].filter((id) => !this.order.has(id)).forEach((id) => this.moved.delete(id));
  }

  private drop(id: string): void {
    this.moved.delete(id);
    this.outside.delete(id);
    this.rows.delete(id);
    this.order.remove(id);
  }
}
