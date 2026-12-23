// The job list as a window onto the engine's list (FEATURES §5 "Job list",
// ARCHITECTURE §9.2): the first read brings the start of the order with its
// rows, the rest of the order is read a page of ids at a time as the person
// scrolls, the rows in and near view are read by id, and only those are held. An answer to an earlier query is never applied.

import type { WindowPhase } from "./listPhase";
import { isSameReading, type ListParams, type ListQuery } from "./listQuery";
import { ListReader } from "./listReader";
import type { ReadFailure } from "./listRead";
import { WindowRows } from "./listRows";
import { LIST_SIZES, type ListSizes } from "./listSizes";
import { NO_METER } from "./listOrder";
import { liveOrder } from "./liveOrder";
import { type Anchor, ViewAnchor } from "./listAnchor";
import { PinCheck } from "./listPinned";
import { ReadWaits } from "./listWaits";
import type { WindowDeps } from "./listWindowDeps";
import type { Row } from "./tableOrder";

export type { WindowPhase } from "./listPhase";
export type { WindowDeps } from "./listWindowDeps";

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
  private readonly anchor = new ViewAnchor();
  /** The engine is away: nothing is read until it is back. */
  private isAwayNow = false;
  private readonly pinCheck: PinCheck;
  /** How many times a live sort ordered the rows held, which moves them as a read from the top does. */
  private liveSorts = 0;
  /** Runs once the read under way brings its first page. */
  private readonly waits = new ReadWaits();

  constructor(deps: WindowDeps) {
    this.deps = deps;
    this.sizes = deps.sizes ?? LIST_SIZES;
    this.held = new WindowRows(deps.meter ?? NO_METER, this.sizes.maxRows);
    const more = () => (deps.onChange(), this.pump());
    const onLetGo = () => (deps.onLetGo?.(), deps.onChange());
    this.pinCheck = new PinCheck({ api: deps.api, held: this.held, onMarked: () => this.changed(), onFailed: (error) => this.noteCheck(error), onPlaced: deps.onChange, onLetGo });
    /** A read that stops lets go of what waited for it. */
    const onChange = () => (this.reader.phase.isStopped ? this.pinCheck.letGo() : undefined, deps.onChange());
    const onPage = () => (this.findAnchor(), this.reader.isKeeping ? undefined : this.checkPinned(), this.waits.paged(this.reader.isAwaitingPage), more());
    this.reader = new ListReader({ source: { api: deps.api, sizes: this.sizes }, scheduler: deps.scheduler, held: this.held, onChange, onPage, onMore: more, onCursorLost: () => this.rebuild() });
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
    this.restart(null, isSameSearch ? 0 : null);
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
   * their place at once, and the view goes back to the row it was on. Under
   * a live sort the new read comes in the order the list is read in.
   */
  rebuild(): void {
    this.held.distrust();
    const id = this.held.ids()[this.range.first];
    const until = this.range.last + this.sizes.lookahead;
    this.restart(id === undefined ? null : { id, until }, until);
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

  /** `keepThrough`: the rows shown stay until the new read holds more ids than that, as a new sort or filter of the same search keeps them until its first page; `null`: they go at once. */
  private restart(anchor: Anchor | null, keepThrough: number | null): void {
    this.reader.restart(this.query.params, keepThrough);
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
