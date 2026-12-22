// The jobs the window knows, kept current from engine events, and the
// order the job list shows them in (FEATURES §5 "Job list").

import type { JobProgress, JobStateEvent, JobView } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";
import { ALL, isInView, type View } from "../sidebar/views";
import { viewState } from "./format";
import { type Touch, touchOf } from "./jobTouch";
import { byAdded, byPosition, comparer, LIVE_KEYS, type Row, type Sort } from "./tableOrder";

export type { Direction, Row, Sort, SortKey } from "./tableOrder";

/** What an event did to the table. */
export type Change = "none" | "rows" | "membership" | "resync";

/** The row field for the bytes hashed, absent when unknown. */
function verified(bytes: number | undefined): Pick<Row, "verifiedBytes"> {
  return bytes === undefined ? {} : { verifiedBytes: bytes };
}

/** A row's revision after an event for its job; a job the table did not have starts at 0. */
function nextRevision(existing: Row | undefined): number {
  return existing === undefined ? 0 : existing.revision + 1;
}

export class JobTable {
  private rows = new Map<string, Row>();
  /** Every job, in display order. */
  private order: string[] = [];
  /** The ids of `order` the list shows: the view's jobs, and selected ones that left it. */
  private shown: string[] = [];
  private currentView: View = ALL;
  private kept: ReadonlySet<string> = new Set();
  /** The ids a search found; `null` when none runs. */
  private matches: ReadonlySet<string> | null = null;
  private currentSort: Sort | null = null;
  private memberCount = 0;
  private touched: Touch[] = [];

  /** Replaces every job, as after `job.list`. */
  load(jobs: readonly JobView[]): void {
    const before = this.rows;
    this.rows = new Map(jobs.map((job) => [job.id, { job, speed: 0, connections: 0, revision: nextRevision(before.get(job.id)) }]));
    this.reorder();
  }

  /** The rows the list shows. */
  get size(): number {
    return this.shown.length;
  }

  /** The rows of the view, and of the search's results, that the list shows; selected jobs kept on screen after they left are not among them. */
  get members(): number {
    return this.memberCount;
  }

  /** Every job the table knows, whatever the view. */
  *jobs(): Generator<JobView> {
    for (const row of this.rows.values()) {
      yield row.job;
    }
  }

  /** Whether the job belongs to the view and to the search's results, as against a selected job kept on screen after it left. */
  isMember(id: string): boolean {
    const row = this.rows.get(id);
    return row !== undefined && isInView(this.currentView, row.job) && (this.matches === null || this.matches.has(id));
  }

  /** Shows only these jobs of the view; `null` ends the search. Returns whether the list changed. */
  setMatches(ids: ReadonlySet<string> | null): boolean {
    this.matches = ids;
    return this.refilter();
  }

  get sort(): Sort | null {
    return this.currentSort;
  }

  /** Ids in display order. */
  ids(): readonly string[] {
    return this.shown;
  }

  /** Shows only this view's jobs, in the view's default order. */
  setView(view: View): void {
    this.currentView = view;
    this.kept = new Set();
    this.reorder();
  }

  /** A job that leaves the view stays while selected; returns whether the list changed. */
  keep(ids: ReadonlySet<string>): boolean {
    this.kept = ids;
    return this.refilter();
  }

  row(id: string): Row | undefined {
    return this.rows.get(id);
  }

  /** The job added with `input`, compared as the engine writes URLs. */
  withInput(input: string): Row | undefined {
    const written = URL.parse(input)?.href ?? input;
    return [...this.rows.values()].find((row) => row.job.input === written);
  }

  /** `null` returns to the default order: newest first. */
  setSort(sort: Sort | null): void {
    this.currentSort = sort;
    this.reorder();
  }

  /** What the last event changed in the jobs it named that a search can notice. */
  get touches(): readonly Touch[] {
    return this.touched;
  }

  apply(notification: EngineNotification): Change {
    this.touched = [];
    const params = notification.params as Record<string, unknown>;
    switch (notification.method) {
      case "job.added":
      case "job.updated":
        return this.put(params["job"] as JobView);
      case "job.state":
        return this.changeState(params as unknown as JobStateEvent);
      case "job.removed":
        return this.remove(params["id"] as string);
      case "job.progress":
        return this.progress(params["jobs"] as JobProgress[]);
      case "events.resync":
        return "resync";
      default:
        return "none";
    }
  }

  private put(job: JobView): Change {
    const existing = this.rows.get(job.id);
    // Bytes hashed belong to one verification: one that ended leaves none for the next.
    const isStillVerifying = job.state === "verifying" && existing?.job.state === "verifying";
    this.rows.set(job.id, { job, speed: existing?.speed ?? 0, connections: existing?.connections ?? 0, revision: nextRevision(existing), ...verified(isStillVerifying ? existing.verifiedBytes : undefined) });
    if (existing !== undefined) {
      return this.settle(existing.job, job);
    }
    this.insert(job.id);
    return "membership";
  }

  /** A changed job moves the list only when it joined or left the view, or a queue's order changed. */
  private settle(before: JobView, after: JobView): Change {
    this.note(touchOf(before, after));
    return this.arrange(before, after);
  }

  private note(touch: Touch | undefined): void {
    if (touch !== undefined) {
      this.touched.push(touch);
    }
  }

  private arrange(before: JobView, after: JobView): Change {
    const isOrderChange = this.currentView.kind === "queue" && this.currentSort === null && before.position !== after.position;
    if (isOrderChange) {
      this.reorder();
      return "membership";
    }
    const isMovedAcross = isInView(this.currentView, before) !== isInView(this.currentView, after);
    return isMovedAcross && this.refilter() ? "membership" : "rows";
  }

  private changeState(event: JobStateEvent): Change {
    const existing = this.rows.get(event.id);
    const isDownloading = viewState(event.job.state) === "downloading";
    this.rows.set(event.id, {
      job: event.job,
      speed: isDownloading ? (existing?.speed ?? 0) : 0,
      connections: isDownloading ? (existing?.connections ?? 0) : 0,
      revision: nextRevision(existing),
    });
    if (existing === undefined) {
      this.insert(event.id);
      return "membership";
    }
    return this.settle(existing.job, event.job);
  }

  private remove(id: string): Change {
    if (!this.rows.delete(id)) {
      return "none";
    }
    this.order = this.order.filter((existing) => existing !== id);
    this.refilter();
    return "membership";
  }

  private progress(updates: readonly JobProgress[]): Change {
    let change: Change = "none";
    for (const update of updates) {
      const row = this.rows.get(update.id);
      if (row === undefined) {
        continue;
      }
      const job = { ...row.job, completedBytes: update.completedBytes, totalBytes: update.totalBytes ?? row.job.totalBytes };
      this.note(touchOf(row.job, job));
      this.rows.set(update.id, { job, speed: update.bytesPerSecond, connections: update.connections, revision: row.revision, ...verified(update.verifiedBytes) });
      change = "rows";
    }
    return change;
  }

  /** A new job joins in place, except under a live sort, where it goes first. */
  private insert(id: string): void {
    if (this.currentSort !== null && LIVE_KEYS.has(this.currentSort.key)) {
      this.order = [id, ...this.order];
      this.refilter();
      return;
    }
    this.reorder();
  }

  private reorder(): void {
    const byDefault = this.currentView.kind === "queue" ? byPosition : (left: Row, right: Row) => byAdded(right, left);
    const compare = this.currentSort === null ? byDefault : comparer(this.currentSort);
    this.order = [...this.rows.values()].sort(compare).map((row) => row.job.id);
    this.refilter();
  }

  /** Returns whether the shown ids changed. */
  private refilter(): boolean {
    const members = this.order.filter((id) => this.isMember(id));
    this.memberCount = members.length;
    const next = this.kept.size === 0 ? members : this.order.filter((id) => this.kept.has(id) || this.isMember(id));
    const isSame = next.length === this.shown.length && next.every((id, index) => id === this.shown[index]);
    this.shown = isSame ? this.shown : next;
    return !isSame;
  }
}
