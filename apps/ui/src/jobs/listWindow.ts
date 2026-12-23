// The job list as a window onto the engine's list (FEATURES §5 "Job list",
// ARCHITECTURE §9.2): the first read brings the start of the order with its
// rows, the rest of the order is read a page of ids at a time as the person
// scrolls, the rows in and near view are read by id, and only those are held. An answer to an earlier query is never applied.

import type { EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { WindowPhase } from "./listPhase";
import { isSameReading, type ListParams, type ListQuery } from "./listQuery";
import { ListReader } from "./listReader";
import type { ReadFailure } from "./listRead";
import { WindowRows } from "./listRows";
import { LIST_SIZES, type ListSizes } from "./listSizes";
import { type Meter, NO_METER } from "./listOrder";
import { liveOrder } from "./liveOrder";
import type { Row } from "./tableOrder";

export type { WindowPhase } from "./listPhase";

export interface WindowDeps {
  api: EngineApi;
  scheduler: Scheduler;
  /** The order, a row, the count, or the phase changed. */
  onChange: () => void;
  /** A read from the top found the row the view was on, at this index. */
  onAnchor: (index: number) => void;
  /** Counts the work done on the order; none is counted by default. */
  meter?: Meter;
  /** How much is read and held at a time; FEATURES' sizes by default. */
  sizes?: ListSizes;
}

const NOTHING: ListQuery = { params: null, live: null };

export class ListWindow {
  private readonly deps: WindowDeps;
  private readonly held: WindowRows;
  private readonly reader: ListReader;
  private readonly sizes: ListSizes;
  private query: ListQuery = NOTHING;
  private range = { first: 0, last: 0 };
  /** The index the order must be read through, for a key that goes to the end. */
  private through = -1;
  private anchor: { id: string; until: number } | null = null;
  /** How many times a live sort ordered the rows held, which moves them as a read from the top does. */
  private liveSorts = 0;
  /** Runs once the read under way brings its first page. */
  private onRead: (() => void) | null = null;
  /** A change of the order is told once the work that made it is done. */
  private isOrderTold = false;

  constructor(deps: WindowDeps) {
    this.deps = deps;
    this.sizes = deps.sizes ?? LIST_SIZES;
    this.held = new WindowRows(deps.meter ?? NO_METER, this.sizes.maxRows, () => this.orderChanged());
    const more = () => (deps.onChange(), this.pump());
    const onPage = () => (this.findAnchor(), this.read(), more());
    this.reader = new ListReader({ source: { api: deps.api, sizes: this.sizes }, scheduler: deps.scheduler, held: this.held, onChange: deps.onChange, onPage, onMore: more, onCursorLost: () => this.rebuild() });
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

  /** Whether the read under way has yet to bring its first page, so the order held is not yet its own. */
  /** Where the next page of ids begins; `undefined` before the first page and after the last. */
  get nextCursor(): string | undefined {
    return this.reader.pages.nextCursor;
  }

  get isAwaitingPage(): boolean {
    return this.reader.isAwaitingPage;
  }

  /** Runs `run` once the read under way brings its first page, in place of what was to run then. */
  whenRead(run: () => void): void {
    this.onRead = run;
  }

  /** Counts the reads from the top and the live sorts that ordered the rows held, so work begun under one is not applied to the next. */
  get epoch(): number {
    return this.reader.generation + this.liveSorts;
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
   * orders what is read instead, and the same query again does nothing. Leaving a live sort for the order read in
   * reads that order again, as the rows held are no longer in it.
   */
  setQuery(next: ListQuery): void {
    const before = this.query;
    const isSame = before !== NOTHING && isSameReading(before, next);
    if (isSame && JSON.stringify(before.live) === JSON.stringify(next.live)) {
      return;
    }
    this.query = next;
    const isLeavingLive = before.live !== null && next.live === null;
    if (isSame && !isLeavingLive) {
      this.applyLive();
      return;
    }
    const isSameSearch = before.params !== null && next.params !== null && before.params.query === next.params.query;
    this.restart(null, isSameSearch ? 0 : null, isSame);
  }

  /** Reads `next` from the top and goes to the job `id`, as a list built again after the engine's return does. */
  openAt(next: ListQuery, id: string): void {
    this.query = next;
    this.restart({ id, until: this.sizes.anchorSearch }, null);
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

  /**
   * Reads again from the top through the view and its lookahead, as after
   * lost events, when the engine no longer takes a cursor, or when too many
   * jobs changed to check: nothing read before is trusted. The order and
   * rows shown stay until the new read reaches past the view, then it takes
   * their place at once, and the view goes back to the row it was on; an
   * older list's, shown while a new one's first page has not come, still
   * go when that page comes. Under
   * a live sort the new read comes in the order the list is read in.
   */
  rebuild(): void {
    this.held.distrust();
    const id = this.held.ids()[this.range.first];
    const until = this.range.last + this.sizes.lookahead;
    this.restart(id === undefined ? null : { id, until }, this.reader.keepFor(until), true);
  }

  stop(): void {
    this.reader.stop();
  }

  /** A check of what events touched failed, or answered again: the banner says so, and the rows shown stay. */
  noteCheck(error: unknown): void {
    if (this.reader.phase.note(error)) {
      this.deps.onChange();
    }
  }

  /** Events changed the rows held or the order. */
  changed(): void {
    this.deps.onChange();
    this.pump();
  }

  /**
   * The order shown changed, by whatever changed it: it is shown again, and
   * what it now puts in and near view is read, once the work that changed it
   * is done, so no caller can leave rows unread by forgetting to ask. Changes
   * until the scheduler's next turn are told once, so a burst of removals
   * still costs one pass over the order.
   */
  private orderChanged(): void {
    if (this.isOrderTold) {
      return;
    }
    this.isOrderTold = true;
    this.deps.scheduler.after(0, () => {
      this.isOrderTold = false;
      this.changed();
    });
  }

  /** `keepThrough`: the rows shown stay until the new read holds more ids than that, as a new sort or filter of the same search keeps them until its first page; `null`: they go at once. `isSameList`: a read again of the list shown, which keeps its marks. */
  private restart(anchor: ListWindow["anchor"], keepThrough: number | null, isSameList = false): void {
    this.reader.restart(this.query.params, keepThrough, isSameList);
    this.through = -1;
    this.anchor = anchor;
    this.deps.onChange();
    this.pump();
  }

  private pump(): void {
    const through = Math.max(this.range.last + this.sizes.lookahead, this.through, this.anchor?.until ?? -1);
    this.reader.pump(this.query.params, { range: this.range, through });
  }

  private read(): void {
    const run = this.onRead;
    if (run !== null && !this.reader.isAwaitingPage) {
      this.onRead = null;
      run();
    }
  }

  private findAnchor(): void {
    if (this.anchor === null || this.reader.isKeeping) {
      return;
    }
    const index = this.held.indexOf(this.anchor.id);
    const isOver = this.isComplete || this.held.length > this.anchor.until;
    if (index >= 0 || isOver) {
      this.anchor = null;
      this.deps.onAnchor(Math.max(0, index));
    }
  }

  /** A live sort orders the rows held, once; ids whose rows are not held keep their places after them, and those it brings into view are read. */
  private applyLive(): void {
    const live = this.query.live;
    if (live !== null) {
      this.liveSorts += 1;
      this.held.reorder(liveOrder(this.held.ids(), (id) => this.held.row(id), live));
    }
    this.deps.onChange();
    this.pump();
  }
}
