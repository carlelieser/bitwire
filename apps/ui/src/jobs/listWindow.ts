// The job list as a window onto the engine's list (FEATURES §5 "Job list",
// ARCHITECTURE §9.2): the first read brings the start of the order with its
// rows, the rest of the order is read a page of ids at a time as the person
// scrolls, the rows in and near view are read by id, and only those are held. An answer to an earlier query is never applied.
// What can be read of it as it stands is WindowState (listWindowState.ts).

import { isSameReading, type ListQuery } from "./listQuery";
import { ListReader } from "./listReader";
import { WindowRows } from "./listRows";
import { LIST_SIZES, type ListSizes } from "./listSizes";
import { NO_METER } from "./listOrder";
import { liveOrder } from "./liveOrder";
import { type Anchor, ViewAnchor } from "./listAnchor";
import { PinCheck } from "./listPinned";
import { ReadWaits } from "./listWaits";
import type { WindowDeps } from "./listWindowDeps";
import { NOTHING, WindowState } from "./listWindowState";

export type { WindowPhase } from "./listPhase";
export type { WindowDeps } from "./listWindowDeps";

export class ListWindow extends WindowState {
  private readonly deps: WindowDeps;
  protected readonly held: WindowRows;
  protected readonly reader: ListReader;
  private readonly sizes: ListSizes;
  /** The index the order must be read through, for a key that goes to the end. */
  private through = -1;
  private readonly anchor = new ViewAnchor();
  /** The engine is away: nothing is read until it is back. */
  private isAwayNow = false;
  private readonly pinCheck: PinCheck;
  /** How many times a live sort ordered the rows held, which moves them as a read from the top does. */
  private liveSorts = 0;
  /** Runs once the read under way brings its first page. */
  private readonly waits = new ReadWaits();
  /** A change of the order is told once the work that made it is done. */
  private isOrderTold = false;

  constructor(deps: WindowDeps) {
    super();
    this.deps = deps;
    this.sizes = deps.sizes ?? LIST_SIZES;
    this.held = new WindowRows(deps.meter ?? NO_METER, this.sizes.maxRows, () => this.orderChanged());
    const more = () => (deps.onChange(), this.pump());
    const onLetGo = () => (deps.onLetGo?.(), deps.onChange());
    this.pinCheck = new PinCheck({ api: deps.api, held: this.held, onMarked: () => this.changed(), onFailed: (error) => this.noteCheck(error), onPlaced: deps.onChange, onLetGo });
    /** A read that stops lets go of what waited for it. */
    const onChange = () => (this.reader.phase.isStopped ? this.pinCheck.letGo() : undefined, deps.onChange());
    const onPage = () => (this.findAnchor(), this.reader.isKeeping ? undefined : this.checkPinned(), this.waits.paged(this.reader.isAwaitingPage), more());
    this.reader = new ListReader({ source: { api: deps.api, sizes: this.sizes }, scheduler: deps.scheduler, held: this.held, onChange, onPage, onMore: more, onCursorLost: () => this.rebuild() });
  }

  /** Runs `run` once the read under way brings its first page, in place of what was to run then. */
  whenRead(run: () => void): void {
    this.waits.whenRead(run);
  }

  /** Whether a new query is yet to say which selected jobs it does not match, so an action on them waits. */
  get isPlacing(): boolean {
    const isStopped = this.isAwayNow || this.reader.phase.isStopped;
    return !isStopped && this.pinCheck.isPending(this.reader.generation);
  }

  /** Whether an action waits for the selected jobs to be placed. */
  get isHolding(): boolean {
    return this.pinCheck.isHolding;
  }

  /** A key or a click in the list lets go of the action that waits: it never runs. */
  letGo(): void {
    this.pinCheck.letGo();
  }

  /** Runs `run` once the current query has said which selected jobs it does not match: now, unless it is yet to. */
  whenPlaced(run: () => void): void {
    if (!this.isPlacing) {
      return run();
    }
    this.pinCheck.hold(run);
    this.deps.onChange();
  }

  /** Counts the reads from the top and the live sorts that ordered the rows held, so work begun under one is not applied to the next. */
  get epoch(): number {
    return this.reader.generation + this.liveSorts;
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

  /** Selected jobs, by id: they stay on screen, marked, after they leave the list. */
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
    this.pinCheck.letGo();
  }

  get isAway(): boolean {
    return this.isAwayNow;
  }

  /**
   * The engine went away: reads under way are let go, retries cancelled, and
   * nothing is read again; the rows shown stay. Its return builds a new
   * window, opened at the job in view, so this one never reads again.
   */
  pause(): void {
    this.isAwayNow = true;
    this.reader.stop();
    this.pinCheck.letGo();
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
  private restart(anchor: Anchor | null, keepThrough: number | null, isSameList = false): void {
    this.reader.restart(this.query.params, keepThrough, isSameList);
    this.pinCheck.begin(this.reader.generation);
    if (this.query.params === null) {
      this.checkPinned();
    }
    this.through = -1;
    this.anchor.set(anchor);
    this.deps.onChange();
    this.pump();
  }

  private pump(): void {
    if (this.isAwayNow) {
      return;
    }
    const through = Math.max(this.range.last + this.sizes.lookahead, this.through, this.anchor.until);
    this.reader.pump(this.query.params, { range: this.range, through });
  }

  private findAnchor(): void {
    const index = this.reader.isKeeping ? null : this.anchor.found(this.held, this.isComplete);
    if (index !== null) {
      this.deps.onAnchor(index);
    }
  }

  /** After the first page of a new query: selected jobs it does not match stay on screen, marked. */
  private checkPinned(): void {
    const generation = this.reader.generation;
    this.pinCheck.run(generation, this.query.params, () => generation === this.reader.generation);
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
