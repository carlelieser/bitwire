// What the job list's window holds, as it stands: the ids read so far in
// the list's order, the rows of some of them, the count, the selected jobs
// and the marks on them, and the read from the top behind the order shown.
// How reads and checks change it is WindowRows (listRows.ts).

import { IdOrder, type Meter } from "./listOrder";
import type { Row } from "./tableOrder";

/** A read from the top behind the order shown: its ids, the jobs whose rows it read, its count, and where it ends. */
export interface FreshRead {
  order: IdOrder;
  read: Set<string>;
  count: number | undefined;
  edge: readonly string[];
  /** Whether it reads the list the order shown is of, whose marks then still hold. */
  isSameList: boolean;
}

/** The state the window's rows are in, and what can be read of it. */
export class HeldRows {
  protected readonly order: IdOrder;
  protected readonly rows = new Map<string, Row>();
  protected readonly outside = new Set<string>();
  protected pinned: ReadonlySet<string> = new Set();
  protected readonly awaiting = new Set<string>();
  /** Jobs the engine said are gone since the selection last let go of them. */
  protected readonly gone = new Set<string>();
  protected pages = 0;
  protected lastPage: readonly string[] = [];
  /** While a read from the top comes in behind the order shown: its ids, and the jobs whose rows it read. */
  protected fresh: FreshRead | null = null;
  /** Rows kept from before a read from the top: shown until read again, and let go once out of reach. */
  protected readonly stale = new Set<string>();
  /** How many jobs the list holds in all, from the engine. */
  count: number | undefined;
  /** How many times the engine has given the count. */
  protected reads = 0;
  protected readonly meter: Meter;
  /** The most rows held; past it, rows far from view are let go. */
  protected readonly maxRows: number;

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

  /** The marked rows kept from before a read from the top: their jobs may be gone, so each is read again by id wherever it is. */
  staleMarked(): string[] {
    return [...this.outside].filter((id) => this.stale.has(id));
  }

  /** Whether the row is one kept from before a read from the top, to be read again. */
  isStale(id: string): boolean {
    return this.stale.has(id);
  }

  /** How many ids the read from the top behind the order shown has; `undefined` when there is none. */
  get freshLength(): number | undefined {
    return this.fresh?.order.length;
  }

  /** How many pages of ids have come, so a check can tell whether the order grew under it. */
  get pageCount(): number {
    return this.pages;
  }

  /** Bumps each time the engine gives the list's count: its first page, and each check of what events touched. */
  get countReads(): number {
    return this.reads;
  }

  /** Whether the job is in the order read or its row is held. */
  knows(id: string): boolean {
    return this.order.has(id) || this.rows.has(id);
  }

  /** Whether the selected job waits where it was for the page that brings it, out of the order read. */
  isAwaiting(id: string): boolean {
    return this.awaiting.has(id);
  }

  /** The order sorted anew, as a live sort does: every row it orders keeps its place, so none waits for a page any more. */
  reorder(order: readonly string[]): void {
    this.order.replace(order);
    this.awaiting.clear();
  }
}
