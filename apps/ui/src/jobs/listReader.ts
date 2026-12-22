// How the job list's window reads (ARCHITECTURE §9.2): its pages of ids, and
// the rows near view by id, each answer applied only to the read from the
// top it was asked for, with failures tried again or stopped as
// ReadPhase decides.

import type { EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import { RowFetch } from "./listFetch";
import { IdPages, type Page } from "./listPages";
import { ReadPhase } from "./listPhase";
import type { ListParams } from "./listQuery";
import type { WindowRows } from "./listRows";

export interface ReaderDeps {
  api: EngineApi;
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
  /** The rows of the read before stay on screen until the first page of this one comes. */
  private isStale = false;

  constructor(deps: ReaderDeps) {
    this.deps = deps;
    this.pages = new IdPages(deps.api);
    this.fetcher = new RowFetch(deps.api, deps.held);
    this.phase = new ReadPhase(deps.scheduler);
  }

  /** A read from the top of `params`; `keep`: the rows shown stay until its first page comes. */
  restart(params: ListParams | null, keep: boolean): void {
    this.generation += 1;
    this.pages.reset();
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
    const needsIds = !this.pages.isStarted || held.length <= wanted.through;
    if (needsIds && this.pages.canRead) {
      void this.readNext(params, this.generation);
    }
    const missing = this.isStale ? [] : this.fetcher.missing(wanted.range);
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
    if (this.isStale) {
      this.isStale = false;
      held.clear(undefined);
    }
    held.append(page.ids);
    held.take(page.jobs ?? []);
    held.count = this.pages.isStarted ? held.count : page.total;
    this.pages.done(page);
    this.phase.ready();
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
