// How what the job list's window holds changes: pages of ids, rows read,
// reads from the top, checks of what events touched, and the selected jobs
// kept on screen after they left the list (FEATURES §5 "Sorting and order").
// What it holds is HeldRows (listHeld.ts).

import type { JobView } from "../engine/rpc.gen";
import { HeldRows } from "./listHeld";
import { IdOrder } from "./listOrder";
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
export class WindowRows extends HeldRows {
  /** A marked job the list matches again, kept from a read before: it leaves the order, unmarked, for its page to bring. */
  unmark(id: string): void {
    this.outside.delete(id);
    this.order.remove(id);
  }

  /** Every marked row leaves the order: what is shown is what the read found. */
  unmarkAll(): void {
    [...this.outside].forEach((id) => this.unmark(id));
  }

  /** Selected jobs the list no longer matches, not in the order read: they go first, marked, and are not counted; no page put them there. */
  keepOutside(ids: readonly string[]): void {
    const kept = ids.filter((id) => this.pinned.has(id) && !this.order.has(id));
    kept.forEach((id) => this.outside.add(id));
    this.order.replace([...kept, ...this.order.ids()]);
  }

  /** A read from the top begins behind the order shown, which stays until `adopt`. */
  beginFresh(isSameList: boolean): void {
    this.fresh = { order: new IdOrder(this.meter), read: new Set(), count: undefined, edge: [], isSameList };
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
    marked.forEach((id) => (this.outside.add(id), this.stale.add(id)));
    this.awaiting.clear();
    this.lastPage = fresh.edge;
    [...this.rows.keys()].filter((id) => !fresh.read.has(id)).forEach((id) => this.stale.add(id));
    this.count = fresh.count;
    this.reads += 1;
  }

  /** No row held is trusted, as after lost events: each stays shown until read again, and goes once out of reach. */
  distrust(): void {
    [...this.rows.keys()].forEach((id) => this.stale.add(id));
  }

  /** Lets go of the stale rows outside `keep` but marked ones, which are read again wherever they are; returns those left, to be read again. */
  forgetStale(keep: readonly string[]): string[] {
    const kept = new Set(keep);
    [...this.stale].filter((id) => !kept.has(id) && !this.outside.has(id)).forEach((id) => (this.stale.delete(id), this.rows.delete(id)));
    return [...this.stale];
  }

  /** The list's count from the engine, for the read from the top behind the order shown while there is one. */
  counted(count: number | undefined): void {
    if (this.fresh === null) {
      this.count = count;
      this.reads += 1;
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
   * awaited this page, or was marked: a page that brings it says it matches.
   */
  append(ids: readonly string[]): void {
    this.pages += 1;
    if (this.fresh !== null) {
      this.fresh.order.append(ids);
      this.fresh.edge = ids.slice(-EDGE);
      return;
    }
    ids.filter((id) => this.awaiting.delete(id) || this.outside.delete(id)).forEach((id) => this.order.remove(id));
    this.order.append(ids);
    this.lastPage = ids.slice(-EDGE);
  }

  /** A selected job that matches but sorts past the rows read stays where it is until the page that brings it moves it there. */
  awaitPage(id: string): void {
    this.awaiting.add(id);
  }

  /** A job a check places anew waits for no page it waited for before. */
  unawait(id: string): void {
    this.awaiting.delete(id);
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
    this.gone.add(id);
  }

  /** The jobs gone since the last call, for the selection to let go of. */
  takeGone(): ReadonlySet<string> {
    const gone = new Set(this.gone);
    this.gone.clear();
    return gone;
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
    this.counted(count);
  }

  /**
   * Lets go of rows far from view once more than the most rows are held,
   * selected or not: a selection holds ids, and a row let go is read again by
   * id when it comes back into view.
   */
  evict(first: number, last: number): void {
    if (this.rows.size <= this.maxRows) {
      return;
    }
    const keep = new Set(this.order.ids().slice(Math.max(0, first - this.maxRows / 4), last + this.maxRows / 4));
    this.meter.count(keep.size + this.rows.size);
    [...this.rows.keys()].filter((id) => !keep.has(id)).forEach((id) => this.rows.delete(id));
  }

  private drop(id: string): void {
    this.stale.delete(id);
    this.outside.delete(id);
    this.rows.delete(id);
    this.order.remove(id);
  }
}
