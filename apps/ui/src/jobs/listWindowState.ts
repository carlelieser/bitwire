// What can be read of the job list's window as it stands (FEATURES §5 "Job
// list"): the order and rows held, the count, the phase of its reads, and
// the query and view it has. How it reads and changes is ListWindow
// (listWindow.ts).

import type { WindowPhase } from "./listPhase";
import type { ListParams, ListQuery } from "./listQuery";
import type { ListReader } from "./listReader";
import type { ReadFailure } from "./listRead";
import type { WindowRows } from "./listRows";
import type { Row } from "./tableOrder";

export const NOTHING: ListQuery = { params: null, live: null };

/** The window's state, and what is read of it. */
export abstract class WindowState {
  protected abstract readonly held: WindowRows;
  protected abstract readonly reader: ListReader;
  protected query: ListQuery = NOTHING;
  protected range = { first: 0, last: 0 };

  /** The ids read so far, in the list's order. */
  ids(): readonly string[] {
    return this.held.ids();
  }

  row(id: string): Row | undefined {
    return this.held.row(id);
  }

  /** How many jobs the list holds in all, from the engine; `undefined` until the first page. */
  get total(): number | undefined {
    return this.held.count;
  }

  /** Bumps each time the engine gives the list's count, so what follows it can read again. */
  get countReads(): number {
    return this.held.countReads;
  }

  /** How many rows the list has, read or not: the jobs it holds and the selected ones kept on screen, marked, after they stopped matching. */
  get extent(): number {
    return Math.max(this.held.length, (this.held.count ?? 0) + this.held.outsideCount);
  }

  get phase(): WindowPhase {
    return this.reader.phase.phase;
  }

  get lastFailure(): ReadFailure | null {
    return this.reader.phase.failure;
  }

  /** The live sort in force, if any. */
  get sort(): ListQuery["live"] {
    return this.query.live;
  }

  /** What the reads are made with; `null` while nothing is listed. */
  get params(): ListParams | null {
    return this.query.params;
  }

  /** Whether every page of the order is in. */
  get isComplete(): boolean {
    return this.reader.pages.isComplete;
  }

  /** Where the next page of ids begins; `undefined` before the first page and after the last. */
  get nextCursor(): string | undefined {
    return this.reader.pages.nextCursor;
  }

  /** Whether the read under way has yet to bring its first page, so the order held is not yet its own. */
  get isAwaitingPage(): boolean {
    return this.reader.isAwaitingPage;
  }

  /** The rows in view, as `show` last gave them. */
  get view(): { first: number; last: number } {
    return this.range;
  }

  /** The rows held and their marks, for events to change. */
  get rows(): WindowRows {
    return this.held;
  }
}
