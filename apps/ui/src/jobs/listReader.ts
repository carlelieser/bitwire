// How the job list's window reads (ARCHITECTURE §9.2): its pages of ids, and
// the rows near view by id, each answer applied only to the read from the
// top it was asked for, with failures tried again or stopped as
// ReadPhase decides.

import type { EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import { RowFetch } from "./listFetch";
import { type Checkpoint, IdPages, type Page } from "./listPages";
import { ReadPhase } from "./listPhase";
import type { ListParams } from "./listQuery";
import { type FirstPage, readFirst } from "./listRead";
import type { WindowRows } from "./listRows";

export interface ReaderDeps {
  api: EngineApi;
  scheduler: Scheduler;
  held: WindowRows;
  /** What the window shows changed. */
  onChange: () => void;
  /** A page of ids came, or the first page read again after lost events. */
  onPage: () => void;
  /** The engine no longer takes the cursor, or the id a read again began after has left the order: the list must be read again from the top. */
  onCursorLost: () => void;
  /** Rows came, or a retry is due: what the window shows changed, and what it wants may need reading. */
  onMore: () => void;
}

/** What the window wants read: the ids through `through`, and the rows near `range`. */
export interface Wanted {
  range: { first: number; last: number };
  through: number;
}

export class ListReader {
  private readonly deps: ReaderDeps;
  readonly pages: IdPages;
  readonly fetcher: RowFetch;
  readonly phase: ReadPhase;
  /** Counts the reads from the top; an answer to any but the latest is dropped. */
  generation = 0;
  /** The rows of the read before stay on screen until the first page of this one comes. */
  private isStale = false;
  /**
   * After lost events: the order read before stays through the id `after`,
   * the pages from there are read again, then the first page, which leads the order
   * and brings the count; the rows in and near view are read again.
   */
  private resumed: { after: string; isBandRead: boolean; isReadingTop: boolean } | null = null;

  constructor(deps: ReaderDeps) {
    this.deps = deps;
    this.pages = new IdPages(deps.api);
    this.fetcher = new RowFetch(deps.api, deps.held);
    this.phase = new ReadPhase(deps.scheduler);
  }

  /** Whether the read under way has yet to bring its first page: the rows shown are the read before's, or none. */
  get isAwaitingPage(): boolean {
    return this.isStale || !this.pages.isStarted;
  }

  /** Whether a read again around the view is still to bring the first page. */
  get isResuming(): boolean {
    return this.resumed !== null;
  }

  /** A read from the top of `params`, or from `from` on; `keep`: the rows shown stay until its first page comes. */
  restart(params: ListParams | null, keep: boolean, from?: Checkpoint): void {
    this.generation += 1;
    this.resumed = from === undefined ? null : { after: from.after, isBandRead: false, isReadingTop: false };
    if (from === undefined) {
      this.pages.reset();
    } else {
      this.pages.resume(from);
    }
    this.fetcher.clear();
    const isNothing = params === null;
    this.isStale = keep && !isNothing;
    if (!this.isStale) {
      this.deps.held.clear(isNothing ? 0 : undefined);
    }
    this.phase.begin(isNothing);
  }

  stop(): void {
    this.generation += 1;
    this.phase.stop();
  }

  /** Reads what `wanted` needs that is neither held nor under way. */
  pump(params: ListParams | null, wanted: Wanted): void {
    if (params === null || this.phase.isStopped) {
      return;
    }
    const held = this.deps.held;
    const needsIds = this.isStale || !this.pages.isStarted || held.length <= wanted.through;
    if (needsIds && this.pages.canRead) {
      void this.readNext(params, this.generation);
    }
    this.resumeTop(params);
    const missing = this.isStale ? [] : this.rowsWanted(wanted.range);
    if (missing.length > 0) {
      void this.fetch(params, missing, this.generation);
    }
    held.evict(wanted.range.first, wanted.range.last);
  }

  /** The rows near view not held; after lost events, the first time, all of them, as they may have changed unseen. */
  private rowsWanted(range: Wanted["range"]): string[] {
    const resumed = this.resumed;
    if (resumed === null || resumed.isBandRead) {
      return this.fetcher.missing(range);
    }
    resumed.isBandRead = true;
    return this.fetcher.band(range);
  }

  private resumeTop(params: ListParams): void {
    const resumed = this.resumed;
    if (resumed !== null && !this.isStale && !resumed.isReadingTop) {
      void this.readTop(params, resumed, this.generation);
    }
  }

  private async readTop(params: ListParams, resumed: NonNullable<ListReader["resumed"]>, generation: number): Promise<void> {
    resumed.isReadingTop = true;
    let page: FirstPage;
    try {
      page = await readFirst(this.deps.api, params);
    } catch (error: unknown) {
      resumed.isReadingTop = false;
      return generation === this.generation ? this.fail(error) : undefined;
    }
    if (generation === this.generation) {
      this.resumed = null;
      this.deps.held.lead(page.ids, page.jobs, page.total);
      this.deps.onPage();
    }
  }

  private async readNext(params: ListParams, generation: number): Promise<void> {
    try {
      const page = await this.pages.read(params);
      if (generation === this.generation) {
        this.takePage(page);
      }
    } catch (error: unknown) {
      if (generation === this.generation) {
        this.pages.done(null);
        this.fail(error);
      }
    }
  }

  private takePage(page: Page): void {
    const held = this.deps.held;
    if (this.isStale && !this.dropStale()) {
      return this.deps.onCursorLost();
    }
    held.append(page.ids);
    held.take(page.jobs ?? []);
    if (!this.pages.isStarted) {
      held.counted(page.total);
    }
    this.pages.done(page);
    this.phase.ready();
    this.deps.onPage();
  }

  /** The first page of a read is in: the order before it goes, or after lost events what follows the id it began after; returns false when that id has left the order. */
  private dropStale(): boolean {
    const held = this.deps.held;
    this.isStale = false;
    if (this.resumed === null) {
      held.clear(undefined);
      return true;
    }
    const at = held.readPlace(this.resumed.after);
    if (at >= 0) {
      held.cut(at + 1);
    }
    return at >= 0;
  }

  private async fetch(params: ListParams, ids: readonly string[], generation: number): Promise<void> {
    const failure = await this.fetcher.read(params, ids, () => generation === this.generation);
    if (generation !== this.generation) {
      return;
    }
    if (failure !== null) {
      return this.fail(failure.error);
    }
    this.deps.onMore();
  }

  private fail(error: unknown): void {
    const failure = this.phase.fail(error, this.deps.onMore);
    if (failure.kind === "cursor") {
      return this.deps.onCursorLost();
    }
    this.deps.onChange();
  }
}
