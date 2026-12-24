// The jobs the window knows, kept current from engine events, and the
// order the job list shows them in (FEATURES §5 "Job list").

import type { JobProgress, JobStateEvent, JobView } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";
import { linkWithoutLogin } from "../request/signIn";
import { ALL, isInView, type View } from "../sidebar/views";
import { viewState } from "./format";
import { byAdded, byPosition, comparer, LIVE_KEYS, type Row, type Sort } from "./tableOrder";

export type { Direction, Row, Sort, SortKey } from "./tableOrder";

/**
 * What an event did to the table. `identity` is a job whose name or input
 * is not what the table had, which can change who a search matches; it may
 * have moved the list as well.
 */
export type Change = "none" | "rows" | "membership" | "identity" | "resync";

/** Whether a job passes the filters. */
export type JobFilter = (job: JobView) => boolean;

/** The filter now in force, or `null`; asked again at each event, so what it reads from the clock or the zone is current. */
export type JobFilterSource = () => JobFilter | null;

function isIdentityChanged(before: JobView, after: JobView): boolean {
  return before.name !== after.name || before.input !== after.input;
}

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
  /** Each input's first job, built when first asked and dropped when a job comes, goes, or changes; progress leaves it. */
  private byInput: Map<string, string> | undefined;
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
  private filterSource: JobFilterSource | null = null;
  /** The Filter popover's conditions as last asked; `null` when none are in force. */
  private filter: JobFilter | null = null;

  /** Replaces every job, as after `job.list`. */
  load(jobs: readonly JobView[]): void {
    const before = this.rows;
    this.byInput = undefined;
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
    return row !== undefined && this.isListed(row.job) && (this.matches === null || this.matches.has(id));
  }

  /** Whether the job is in the view and passes the filters, whatever the search found. */
  private isListed(job: JobView): boolean {
    return isInView(this.currentView, job) && (this.filter === null || this.filter(job));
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

  /** The job added with `input`, compared as the engine writes URLs: without the login a link holds, which the job keeps apart. */
  withInput(input: string): Row | undefined {
    const link = linkWithoutLogin(input);
    const written = URL.parse(link)?.href ?? link;
    this.byInput ??= this.inputIndex();
    const id = this.byInput.get(written);
    return id === undefined ? undefined : this.rows.get(id);
  }

  private inputIndex(): Map<string, string> {
    const index = new Map<string, string>();
    this.rows.forEach((row, id) => index.has(row.job.input) || index.set(row.job.input, id));
    return index;
  }

  /** `null` returns to the default order: newest first. */
  setSort(sort: Sort | null): void {
    this.currentSort = sort;
    this.reorder();
  }

  /** Shows only the jobs that pass; `null` ends the filtering. Returns whether the list changed. */
  setFilter(source: JobFilterSource | null): boolean {
    this.filterSource = source;
    this.askFilter();
    return this.refilter();
  }

  /** Asks the source again; returns whether it named another filter. */
  private askFilter(): boolean {
    const next = this.filterSource?.() ?? null;
    const isChanged = next !== this.filter;
    this.filter = next;
    return isChanged;
  }

  apply(notification: EngineNotification): Change {
    if (this.askFilter()) {
      this.refilter();
    }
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
    this.byInput = undefined;
    this.rows.set(job.id, { job, speed: existing?.speed ?? 0, connections: existing?.connections ?? 0, revision: nextRevision(existing), ...verified(isStillVerifying ? existing.verifiedBytes : undefined) });
    if (existing !== undefined) {
      return this.settle(existing.job, job);
    }
    this.insert(job.id);
    return "membership";
  }

  /** A changed job moves the list only when it joined or left the view, or a queue's order changed. */
  private settle(before: JobView, after: JobView): Change {
    const change = this.arrange(before, after);
    return isIdentityChanged(before, after) ? "identity" : change;
  }

  private arrange(before: JobView, after: JobView): Change {
    const isOrderChange = this.currentView.kind === "queue" && this.currentSort === null && before.position !== after.position;
    if (isOrderChange) {
      this.reorder();
      return "membership";
    }
    const isMovedAcross = this.isListed(before) !== this.isListed(after);
    return isMovedAcross && this.refilter() ? "membership" : "rows";
  }

  private changeState(event: JobStateEvent): Change {
    const view = event.view;
    if (view === undefined) {
      return "none";
    }
    const existing = this.rows.get(event.id);
    const isDownloading = viewState(view.state) === "downloading";
    this.byInput = undefined;
    this.rows.set(event.id, {
      job: view,
      speed: isDownloading ? (existing?.speed ?? 0) : 0,
      connections: isDownloading ? (existing?.connections ?? 0) : 0,
      revision: nextRevision(existing),
    });
    if (existing === undefined) {
      this.insert(event.id);
      return "membership";
    }
    return this.settle(existing.job, view);
  }

  private remove(id: string): Change {
    if (!this.rows.delete(id)) {
      return "none";
    }
    this.byInput = undefined;
    this.order = this.order.filter((existing) => existing !== id);
    this.refilter();
    return "membership";
  }

  private progress(updates: readonly JobProgress[]): Change {
    let change: Change = "none";
    let isMoved = false;
    for (const update of updates) {
      const row = this.rows.get(update.id);
      if (row === undefined) {
        continue;
      }
      const job = { ...row.job, completedBytes: update.completedBytes, totalBytes: update.totalBytes ?? row.job.totalBytes };
      this.rows.set(update.id, { job, speed: update.bytesPerSecond, connections: update.connections, revision: row.revision, ...verified(update.verifiedBytes) });
      change = "rows";
      isMoved ||= this.isListed(row.job) !== this.isListed(job);
    }
    return isMoved && this.refilter() ? "membership" : change;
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
