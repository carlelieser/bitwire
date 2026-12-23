// How the job list's window reads (ARCHITECTURE §9.2): its pages of ids, and
// the rows near view by id, each answer applied only to the read from the
// top it was asked for, with failures tried again or stopped as
// ReadPhase decides.

import type { Scheduler } from "../engine/scheduler";
import { RowFetch } from "./listFetch";
import { IdPages, type Page } from "./listPages";
import { ReadPhase } from "./listPhase";
import type { ListParams } from "./listQuery";
import type { ListSource } from "./listRead";
import type { WindowRows } from "./listRows";

export interface ReaderDeps {
  source: ListSource;
  scheduler: Scheduler;
  held: WindowRows;
  /** What the window shows changed. */
  onChange: () => void;
  /** A page of ids came. */
  onPage: () => void;
  /** The engine no longer takes the cursor: the list must be read again from the top. */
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
  /** While the order shown is the read before's: the read under way comes in behind it until it holds more ids than this, or all of them. */
  private keepThrough: number | null = null;

  constructor(deps: ReaderDeps) {
    this.deps = deps;
    this.pages = new IdPages(deps.source);
    this.fetcher = new RowFetch(deps.source, deps.held);
    this.phase = new ReadPhase(deps.scheduler);
  }

  /** Whether the read under way has yet to bring the order shown: the rows shown are the read before's, or none. */
  get isAwaitingPage(): boolean {
    return this.isKeeping || !this.pages.isStarted;
  }

  /** Whether the order shown is still the read before's. */
  get isKeeping(): boolean {
    return this.keepThrough !== null;
  }

  /**
   * How long a new read from the top of the same list may keep the order
   * shown: `through` when it is this list's, as long as the read it cuts
   * short would have kept an older list's, and `null` when nothing of this
   * list shows yet and nothing is kept, so nothing is to wait behind.
   */
  keepFor(through: number): number | null {
    if (this.keepThrough !== null) {
      return Math.min(this.keepThrough, through);
    }
    return this.pages.isStarted ? through : null;
  }

  /**
   * A read from the top of `params`. `keepThrough`: the order and rows shown
   * stay until this read holds more ids than that, or all of them, then it
   * takes their place at once; `null`: nothing shows until it comes.
   * `isSameList`: a read again of the list shown, as after lost events,
   * which keeps its marks.
   */
  restart(params: ListParams | null, keepThrough: number | null, isSameList: boolean): void {
    this.generation += 1;
    this.pages.reset();
    this.fetcher.clear();
    const isNothing = params === null;
    this.keepThrough = isNothing ? null : keepThrough;
    if (this.keepThrough === null) {
      this.deps.held.clear(isNothing ? 0 : undefined);
    } else {
      this.deps.held.beginFresh(isSameList);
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
    const needsIds = this.isKeeping || !this.pages.isStarted || held.length <= wanted.through;
    if (needsIds && this.pages.canRead) {
      void this.readNext(params, this.generation);
    }
    if (!this.isKeeping) {
      held.forgetStale(this.fetcher.band(wanted.range));
    }
    const missing = this.isKeeping ? [] : this.fetcher.missing(wanted.range);
    if (missing.length > 0) {
      void this.fetch(params, missing, this.generation);
    }
    held.evict(wanted.range.first, wanted.range.last);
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
    if (!this.pages.isStarted) {
      held.counted(page.total);
    }
    held.append(page.ids);
    held.take(page.jobs ?? []);
    this.pages.done(page);
    this.phase.ready();
    const fresh = held.freshLength ?? 0;
    if (this.keepThrough !== null && (fresh > this.keepThrough || this.pages.isComplete)) {
      this.keepThrough = null;
      held.adopt();
    }
    this.deps.onPage();
  }

  private async fetch(params: ListParams, ids: readonly string[], generation: number): Promise<void> {
    const failure = await this.fetcher.read(params, ids, () => generation === this.generation);
    if (generation !== this.generation) {
      return;
    }
    if (failure !== null) {
      return this.fail(failure.error);
    }
    this.phase.ready();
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
