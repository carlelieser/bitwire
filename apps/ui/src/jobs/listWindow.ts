// The job list as a window onto the engine's list (FEATURES §5 "Job list",
// ARCHITECTURE §9.2): the first read brings the start of the order with its
// rows, the rest of the order is read a page of ids at a time as the person
// scrolls, the rows in and near view are read by id, and only those are held. An answer to an earlier query is never applied.

import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import { isSameReading, type ListParams, type ListQuery } from "./listQuery";
import { ReadPhase, type WindowPhase } from "./listPhase";
import { RowFetch } from "./listFetch";
import { type IdsPage, PAGE, readFirst, readIds, type ReadFailure } from "./listRead";
import { WindowRows } from "./listRows";
import { type Meter, NO_METER } from "./listOrder";
import { liveOrder } from "./liveOrder";
import type { Row } from "./tableOrder";

/** Ids read past the last row in view, so scrolling seldom waits. */
const LOOKAHEAD = 200;

export type { WindowPhase } from "./listPhase";

/** How far into the order a list built again looks for the job it was on. */
const ANCHOR_SEARCH = 5 * PAGE;

export interface WindowDeps {
  api: EngineApi;
  scheduler: Scheduler;
  /** The order, a row, the count, or the phase changed. */
  onChange: () => void;
  /** A read from the top found the row the view was on, at this index. */
  onAnchor: (index: number) => void;
  /** Counts the work done on the order; none is counted by default. */
  meter?: Meter;
}

const NOTHING: ListQuery = { params: null, live: null };

export class ListWindow {
  private readonly deps: WindowDeps;
  private readonly held: WindowRows;
  private query: ListQuery = NOTHING;
  /** Counts the reads from the top; an answer to any but the latest is dropped. */
  private generation = 0;
  /** Where the next page of ids starts; `undefined` before the first, `null` after the last. */
  private cursor: string | null | undefined = undefined;
  private isReadingIds = false;
  private readonly fetcher: RowFetch;
  private readonly reads: ReadPhase;
  private range = { first: 0, last: 0 };
  /** The index the order must be read through, for a key that goes to the end. */
  private through = -1;
  private anchor: { id: string; until: number } | null = null;
  /** The rows of the read before stay on screen until the first page of this one comes. */
  private isStale = false;

  constructor(deps: WindowDeps) {
    this.deps = deps;
    this.held = new WindowRows(deps.meter ?? NO_METER);
    this.reads = new ReadPhase(deps.scheduler);
    this.fetcher = new RowFetch(deps.api, this.held);
  }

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

  get phase(): WindowPhase {
    return this.reads.phase;
  }

  get lastFailure(): ReadFailure | null {
    return this.reads.failure;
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
    return this.cursor === null;
  }

  /** Counts the reads from the top, so work begun for one is not applied to the next. */
  get epoch(): number {
    return this.generation;
  }

  /** The rows in view, as `show` last gave them. */
  get view(): { first: number; last: number } {
    return this.range;
  }

  /** The rows held and their marks, for events to change. */
  get rows(): WindowRows {
    return this.held;
  }

  /**
   * Reads `next` from the top; a query that differs only in its live sort
   * orders what is read instead. Leaving a live sort for the order read in
   * reads that order again, as the rows held are no longer in it.
   */
  setQuery(next: ListQuery): void {
    const before = this.query;
    const isSame = before !== NOTHING && isSameReading(before, next);
    this.query = next;
    const isLeavingLive = before.live !== null && next.live === null;
    if (isSame && !isLeavingLive) {
      this.applyLive();
      return;
    }
    const isSameSearch = before.params !== null && next.params !== null && before.params.query === next.params.query;
    this.restart(null, isSameSearch);
  }

  /** Reads `next` from the top and goes to the job `id`, as a list built again after the engine's return does. */
  openAt(next: ListQuery, id: string): void {
    this.query = next;
    this.restart({ id, until: ANCHOR_SEARCH }, false);
  }

  /** The rows from `first` to `last` are in view. */
  show(first: number, last: number): void {
    this.range = { first, last };
    this.pump();
  }

  /** Reads the order through `index`, so the keyboard can go there. */
  reach(index: number): void {
    this.through = Math.max(this.through, index);
    this.pump();
  }

  /** Selected jobs: their rows are held wherever they are, and they stay on screen after they leave. */
  pin(ids: ReadonlySet<string>): void {
    if (this.held.pin(ids)) {
      this.deps.onChange();
    }
    this.pump();
  }

  /** Reads again from the top and finds the row the view was on; as after lost events or the engine's return. */
  reload(): void {
    const id = this.held.ids()[this.range.first];
    this.restart(id === undefined ? null : { id, until: Math.max(this.held.length, this.range.last + 1) }, true);
  }

  stop(): void {
    this.generation += 1;
    this.reads.stop();
  }

  /** A check of what events touched failed, or answered again: the banner says so, and the rows shown stay. */
  noteCheck(error: unknown): void {
    if (this.reads.note(error)) {
      this.deps.onChange();
    }
  }

  /** Events changed the rows held or the order. */
  changed(): void {
    this.deps.onChange();
    this.pump();
  }

  /** `keep`: the rows shown stay until the first page comes, as a new sort or filter of the same search reads. */
  private restart(anchor: ListWindow["anchor"], keep: boolean): void {
    this.generation += 1;
    this.cursor = undefined;
    this.isReadingIds = false;
    this.fetcher.clear();
    const isNothing = this.query.params === null;
    this.isStale = keep && !isNothing;
    if (!this.isStale) {
      this.held.clear(isNothing ? 0 : undefined);
    }
    this.reads.begin(isNothing);
    this.through = -1;
    this.anchor = anchor;
    this.deps.onChange();
    this.pump();
  }

  private pump(): void {
    const params = this.query.params;
    if (params === null || this.reads.isStopped) {
      return;
    }
    if (this.needsIds() && !this.isReadingIds) {
      void this.readNext(params, this.generation);
    }
    const missing = this.isStale ? [] : this.fetcher.missing(this.range);
    if (missing.length > 0) {
      void this.fetch(params, missing, this.generation);
    }
    this.held.evict(this.range.first, this.range.last);
  }

  private needsIds(): boolean {
    if (this.cursor === null) {
      return false;
    }
    const wanted = Math.max(this.range.last + LOOKAHEAD, this.through, this.anchor?.until ?? -1);
    return this.cursor === undefined || this.held.length <= wanted;
  }

  private async readNext(params: ListParams, generation: number): Promise<void> {
    this.isReadingIds = true;
    try {
      const page = await this.readPage(params);
      if (generation === this.generation) {
        this.isReadingIds = false;
        this.takePage(page);
      }
    } catch (error: unknown) {
      if (generation === this.generation) {
        this.isReadingIds = false;
        this.fail(error);
      }
    }
  }

  /** The first page brings its rows; the rest are ids. */
  private async readPage(params: ListParams): Promise<IdsPage & { jobs?: JobView[] }> {
    return this.cursor === undefined ? await readFirst(this.deps.api, params) : await readIds(this.deps.api, params, this.cursor ?? undefined);
  }

  private takePage(page: IdsPage & { jobs?: JobView[] }): void {
    if (this.isStale) {
      this.isStale = false;
      this.held.clear(undefined);
    }
    this.held.append(page.ids);
    this.held.take(page.jobs ?? []);
    this.held.count = this.cursor === undefined ? page.total : this.held.count;
    this.cursor = page.next ?? null;
    this.reads.ready();
    this.findAnchor();
    this.deps.onChange();
    this.pump();
  }

  private findAnchor(): void {
    if (this.anchor === null) {
      return;
    }
    const index = this.held.indexOf(this.anchor.id);
    const isOver = this.cursor === null || this.held.length > this.anchor.until;
    if (index >= 0 || isOver) {
      this.anchor = null;
      this.deps.onAnchor(Math.max(0, index));
    }
  }

  private async fetch(params: ListParams, ids: readonly string[], generation: number): Promise<void> {
    const failure = await this.fetcher.read(params, ids, () => generation === this.generation);
    if (generation !== this.generation) {
      return;
    }
    if (failure !== null) {
      return this.fail(failure.error);
    }
    this.deps.onChange();
    this.pump();
  }

  private fail(error: unknown): void {
    const failure = this.reads.fail(error, () => (this.deps.onChange(), this.pump()));
    if (failure.kind === "cursor") {
      return this.reload();
    }
    this.deps.onChange();
  }

  /** A live sort orders the rows held, once; ids whose rows are not held keep their places after them. */
  private applyLive(): void {
    const live = this.query.live;
    if (live !== null) {
      this.held.reorder(liveOrder(this.held.ids(), (id) => this.held.row(id), live));
    }
    this.deps.onChange();
  }
}
