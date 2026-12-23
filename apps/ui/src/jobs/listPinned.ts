// Selected jobs a new filter hides: the list reads them again by id, and
// those it no longer matches stay on screen at the top, marked (FEATURES §5
// "Sorting and order"), so nothing selected is acted on unseen.

import type { ListParams } from "./listQuery";
import { type ListApi, PAGE, readOrder } from "./listRead";
import type { WindowRows } from "./listRows";

/**
 * Checks the selected jobs the order read does not have, a page of ids a
 * read, and the marked ones kept from the read before; those that match
 * are left to their pages, those the engine no longer has leave, and the
 * rest stay, marked. `isCurrent` says whether the answers are still wanted.
 * Returns whether any stayed.
 */
export async function placePinned(api: ListApi, held: WindowRows, read: { params: ListParams; isCurrent: () => boolean }): Promise<boolean> {
  const missing = held.pinnedIds().filter((id) => !held.isRead(id) || held.isOutside(id));
  const outside: string[] = [];
  for (let start = 0; start < missing.length; start += PAGE) {
    const named = missing.slice(start, start + PAGE);
    const matched = new Set(await readOrder(api, read.params, named));
    if (!read.isCurrent()) {
      return false;
    }
    named.filter((id) => matched.has(id) && held.isOutside(id)).forEach((id) => held.unmark(id));
    const unmatched = named.filter((id) => !matched.has(id));
    const existing = new Set(unmatched.length === 0 ? [] : await readOrder(api, { sort: read.params.sort }, unmatched));
    if (!read.isCurrent()) {
      return false;
    }
    unmatched.filter((id) => !existing.has(id)).forEach((id) => held.remove(id));
    outside.push(...unmatched.filter((id) => existing.has(id)));
  }
  held.keepOutside(outside);
  return outside.length > 0;
}

interface PinCheckDeps {
  api: ListApi;
  held: WindowRows;
  /** Selected jobs stayed on screen, marked. */
  onMarked: () => void;
  /** The check failed for the read still current. */
  onFailed: (error: unknown) => void;
  /** The current read placed the selected jobs, and what waited for it ran. */
  onPlaced: () => void;
  /** What waited was let go, not to run: told once for each time. */
  onLetGo: () => void;
}

/** The check of the selected jobs a read from the top lacks, once its first page is in: one for each read. */
export class PinCheck {
  private readonly deps: PinCheckDeps;
  /** The read from the top whose first page is to check. */
  private due: number | null = null;
  /** The read from the top whose check is under way. */
  private checking: number | null = null;
  /** The read from the top begun last: the current one. */
  private latest: number | null = null;
  /** Actions on selected jobs that wait for the current read to place them. */
  private waiting: (() => void)[] = [];

  constructor(deps: PinCheckDeps) {
    this.deps = deps;
  }

  /** The read from the top `generation` began: what waited for the one before is let go, as it was given on another list. */
  begin(generation: number): void {
    this.letGo();
    this.due = generation;
    this.latest = generation;
  }

  /** Runs `run` once the current read has said which selected jobs it does not match. */
  hold(run: () => void): void {
    this.waiting.push(run);
  }

  /** Whether an action waits for the current read to place the selected jobs. */
  get isHolding(): boolean {
    return this.waiting.length > 0;
  }

  /**
   * What waits is let go and never runs: the read stopped, a new one began,
   * the engine went away, or the person pressed a key or clicked in the list.
   */
  letGo(): void {
    if (this.waiting.length > 0) {
      this.waiting = [];
      this.deps.onLetGo();
    }
  }

  /** Whether the read `generation` is yet to say which selected jobs it does not match: its first page, or the check after it, is to come. */
  isPending(generation: number): boolean {
    return this.due === generation || this.checking === generation;
  }

  /** The first page of the read `generation` is in; `isCurrent` says whether that read still is. */
  run(generation: number, params: ListParams | null, isCurrent: () => boolean): void {
    if (this.due !== generation) {
      return;
    }
    this.due = null;
    if (params === null) {
      return this.settled(generation);
    }
    this.checking = generation;
    placePinned(this.deps.api, this.deps.held, { params, isCurrent })
      .then(
        (isMarked) => isMarked && this.deps.onMarked(),
        (error: unknown) => isCurrent() && this.failed(error),
      )
      .finally(() => this.settled(generation));
  }

  /** The check failed: the marks kept from the read before are unconfirmed, so they go, and the list is as the engine read it. */
  private failed(error: unknown): void {
    this.letGo();
    this.deps.held.unmarkAll();
    this.deps.onMarked();
    this.deps.onFailed(error);
  }

  private settled(generation: number): void {
    if (this.checking === generation) {
      this.checking = null;
    }
    if (generation !== this.latest) {
      return;
    }
    const waiting = this.waiting;
    this.waiting = [];
    waiting.forEach((run) => run());
    this.deps.onPlaced();
  }
}
